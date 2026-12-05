/**
 * Polls (WORDLESS v3, Package B — Polls plugin).
 *
 * Ask one question, get a straight answer: create a poll, watch the
 * votes come in, and export the results as CSV. One vote per visitor
 * is enforced on the server (account, then cookie, then IP — the
 * strongest proof the visitor has). Replacing a poll's answers
 * clears its votes, so the page says so before you save.
 *
 * To put a poll in a post or page, copy its shortcode below, or pick
 * it in the Builder's Poll element — the poll's number is shown in
 * the list.
 */
import { useCallback, useEffect, useState } from "react";
import { api } from "../lib/api";
import type { PollChoice, PollResults, PollResultsVisibility, PollStatus, WordlessPoll } from "../lib/types";
import {
  formatVoteCount,
  pollBlockComment,
  pollChoiceLabel,
  pollIsClosed,
  pollShortcode,
  pollStatusLabel,
  pollVisibilityLabel,
  validatePollDraft,
} from "../lib/polls";
import { EmptyState, ErrorBox, Spinner } from "../components/ui";
import { Card } from "../components/elements";

interface OptionDraft {
  label: string;
  description: string;
  imageUrl: string;
}

function blankOption(): OptionDraft {
  return { label: "", description: "", imageUrl: "" };
}

function toDrafts(poll: WordlessPoll): OptionDraft[] {
  return poll.options.map((o) => ({ label: o.label, description: o.description, imageUrl: o.imageUrl }));
}

export function PollsPage(): React.ReactElement {
  const [polls, setPolls] = useState<WordlessPoll[]>([]);
  const [selected, setSelected] = useState<WordlessPoll | null>(null);
  const [results, setResults] = useState<PollResults | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);

  // New poll draft.
  const [newQuestion, setNewQuestion] = useState("");
  const [newDescription, setNewDescription] = useState("");
  const [newChoice, setNewChoice] = useState<PollChoice>("single");
  const [newAllowChange, setNewAllowChange] = useState(false);
  const [newVisibility, setNewVisibility] = useState<PollResultsVisibility>("after_vote");
  const [newEndsAt, setNewEndsAt] = useState("");
  const [newStatus, setNewStatus] = useState<PollStatus>("published");
  const [newOptions, setNewOptions] = useState<OptionDraft[]>([blankOption(), blankOption()]);

  // Edit draft for the selected poll.
  const [editQuestion, setEditQuestion] = useState("");
  const [editDescription, setEditDescription] = useState("");
  const [editChoice, setEditChoice] = useState<PollChoice>("single");
  const [editAllowChange, setEditAllowChange] = useState(false);
  const [editVisibility, setEditVisibility] = useState<PollResultsVisibility>("after_vote");
  const [editEndsAt, setEditEndsAt] = useState("");
  const [editOptions, setEditOptions] = useState<OptionDraft[]>([]);
  const [replaceOptions, setReplaceOptions] = useState(false);

  const load = useCallback(async () => {
    try {
      const r = await api.listPolls();
      setPolls(r.polls);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to load polls.");
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const selectPoll = useCallback(async (poll: WordlessPoll) => {
    setSelected(poll);
    setEditQuestion(poll.question);
    setEditDescription(poll.description);
    setEditChoice(poll.choice);
    setEditAllowChange(poll.allowChange);
    setEditVisibility(poll.resultsVisibility);
    setEditEndsAt(poll.endsAt ? poll.endsAt.slice(0, 10) : "");
    setEditOptions(toDrafts(poll));
    setReplaceOptions(false);
    try {
      const r = await api.getPollResults(poll.id);
      setResults(r);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to load results.");
      setResults(null);
    }
  }, []);

  const createPoll = async (): Promise<void> => {
    const problem = validatePollDraft(newQuestion, newOptions);
    if (problem !== null) {
      setError(problem);
      return;
    }
    setBusy(true);
    try {
      const poll = await api.createPoll({
        question: newQuestion.trim(),
        description: newDescription.trim() === "" ? undefined : newDescription.trim(),
        choice: newChoice,
        status: newStatus,
        allowChange: newAllowChange,
        resultsVisibility: newVisibility,
        endsAt: newEndsAt === "" ? null : newEndsAt,
        options: newOptions.filter((o) => o.label.trim() !== "").map((o) => ({
          label: o.label.trim(),
          description: o.description.trim() === "" ? undefined : o.description.trim(),
          imageUrl: o.imageUrl.trim() === "" ? undefined : o.imageUrl.trim(),
        })),
      });
      setNewQuestion("");
      setNewDescription("");
      setNewEndsAt("");
      setNewOptions([blankOption(), blankOption()]);
      setNotice(`Poll “${poll.question}” is ${pollStatusLabel(poll.status).toLowerCase()}. Its number is ${poll.id} — use ${pollShortcode(poll.id)} to put it in a post or page.`);
      await load();
      await selectPoll(poll);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to create poll.");
    } finally {
      setBusy(false);
    }
  };

  const saveEdit = async (): Promise<void> => {
    if (!selected) return;
    const options = replaceOptions ? editOptions : undefined;
    if (replaceOptions) {
      const problem = validatePollDraft(editQuestion, editOptions);
      if (problem !== null) {
        setError(problem);
        return;
      }
      if (!window.confirm("Replacing the answers clears every vote on this poll. Continue?")) return;
    }
    setBusy(true);
    try {
      const updated = await api.updatePoll(selected.id, {
        question: editQuestion.trim(),
        description: editDescription.trim(),
        choice: editChoice,
        allowChange: editAllowChange,
        resultsVisibility: editVisibility,
        endsAt: editEndsAt === "" ? null : editEndsAt,
        options: options?.filter((o) => o.label.trim() !== "").map((o) => ({
          label: o.label.trim(),
          description: o.description.trim() === "" ? undefined : o.description.trim(),
          imageUrl: o.imageUrl.trim() === "" ? undefined : o.imageUrl.trim(),
        })),
      });
      setNotice(`Poll “${updated.question}” saved.`);
      await load();
      await selectPoll(updated);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to save poll.");
    } finally {
      setBusy(false);
    }
  };

  const toggleClose = async (poll: WordlessPoll): Promise<void> => {
    try {
      const updated = pollIsClosed(poll) ? await api.reopenPoll(poll.id) : await api.closePoll(poll.id);
      setNotice(`Poll “${updated.question}” is now ${pollStatusLabel(updated.status).toLowerCase()}.`);
      await load();
      await selectPoll(updated);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to change poll status.");
    }
  };

  const deletePoll = async (poll: WordlessPoll): Promise<void> => {
    if (!window.confirm(`Delete the poll “${poll.question}” and all its votes? This cannot be undone.`)) return;
    try {
      await api.deletePoll(poll.id);
      setSelected(null);
      setResults(null);
      setNotice("Poll deleted.");
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to delete poll.");
    }
  };

  const downloadCsv = async (poll: WordlessPoll): Promise<void> => {
    try {
      const res = await fetch(`/api/polls/${poll.id}/results.csv`, { credentials: "same-origin" });
      if (!res.ok) throw new Error(`CSV export failed (${res.status}).`);
      const blob = await res.blob();
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `poll-${poll.id}-results.csv`;
      a.click();
      URL.revokeObjectURL(url);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to export CSV.");
    }
  };

  const moveOption = (list: OptionDraft[], setList: (next: OptionDraft[]) => void, index: number, dir: -1 | 1): void => {
    const next = [...list];
    const to = index + dir;
    if (to < 0 || to >= next.length) return;
    const [moved] = next.splice(index, 1);
    if (moved) next.splice(to, 0, moved);
    setList(next);
  };

  const optionRows = (
    list: OptionDraft[],
    setList: (next: OptionDraft[]) => void,
  ): React.ReactElement => (
    <div>
      {list.map((o, i) => (
        <div key={i} style={{ display: "flex", gap: 8, alignItems: "center", marginBottom: 8, flexWrap: "wrap" }}>
          <input
            value={o.label}
            onChange={(e) => setList(list.map((x, xi) => (xi === i ? { ...x, label: e.target.value } : x)))}
            placeholder={`Answer ${i + 1}`}
            maxLength={120}
            aria-label={`Answer ${i + 1}`}
          />
          <input
            value={o.imageUrl}
            onChange={(e) => setList(list.map((x, xi) => (xi === i ? { ...x, imageUrl: e.target.value } : x)))}
            placeholder="Image URL (optional)"
            maxLength={500}
            aria-label={`Image URL for answer ${i + 1}`}
          />
          <button type="button" onClick={() => moveOption(list, setList, i, -1)} aria-label="Move answer up">↑</button>
          <button type="button" onClick={() => moveOption(list, setList, i, 1)} aria-label="Move answer down">↓</button>
          <button type="button" onClick={() => setList(list.filter((_, xi) => xi !== i))}>Remove</button>
        </div>
      ))}
      <button type="button" disabled={list.length >= 10} onClick={() => setList([...list, blankOption()])}>
        Add answer
      </button>
    </div>
  );

  if (loading) return <Spinner />;

  return (
    <div>
      <h1>Polls</h1>
      <p>Ask one question and let visitors vote — one vote each, counted on the server. Results update live on the page, no reload. A poll goes in a post or page with its shortcode, as a Writer block, or as a Poll element in the Builder.</p>
      {error !== null && <ErrorBox message={error} onDismiss={() => setError(null)} />}
      {notice !== null && <p role="status">{notice}</p>}

      <Card title="Polls">
        {polls.length === 0 ? (
          <EmptyState>No polls yet — write your first question below.</EmptyState>
        ) : (
          <table>
            <thead><tr><th>Question</th><th>Number</th><th>Status</th><th>Answers</th><th></th><th></th></tr></thead>
            <tbody>
              {polls.map((p) => (
                <tr key={p.id}>
                  <td>{p.question}</td>
                  <td>{p.id}</td>
                  <td>{pollStatusLabel(p.status)}{p.endsAt !== null && p.status !== "closed" ? ` · ends ${p.endsAt.slice(0, 10)}` : ""}</td>
                  <td>{p.options.length}</td>
                  <td><button type="button" onClick={() => void selectPoll(p)}>Results</button></td>
                  <td>
                    <button type="button" onClick={() => void toggleClose(p)}>
                      {pollIsClosed(p) ? "Reopen" : "Close"}
                    </button>{" "}
                    <button type="button" onClick={() => void deletePoll(p)}>Delete</button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </Card>

      <Card title="New poll">
        <label>Question<input value={newQuestion} onChange={(e) => setNewQuestion(e.target.value)} maxLength={200} placeholder="Tea or coffee?" /></label>
        <label>Description (optional)<input value={newDescription} onChange={(e) => setNewDescription(e.target.value)} maxLength={500} placeholder="A sentence to set the scene" /></label>
        <label>
          How many answers can one person pick?
          <select value={newChoice} onChange={(e) => setNewChoice(e.target.value as PollChoice)}>
            <option value="single">Pick one</option>
            <option value="multiple">Pick more than one</option>
          </select>
        </label>
        <label>
          <input type="checkbox" checked={newAllowChange} onChange={(e) => setNewAllowChange(e.target.checked)} /> Let people change their vote
        </label>
        <label>
          Who sees the results?
          <select value={newVisibility} onChange={(e) => setNewVisibility(e.target.value as PollResultsVisibility)}>
            <option value="after_vote">After voting</option>
            <option value="always">Everyone, right away</option>
            <option value="after_close">Once voting closes</option>
          </select>
        </label>
        <label>End date (optional)<input type="date" value={newEndsAt} onChange={(e) => setNewEndsAt(e.target.value)} /></label>
        <label>
          Start as
          <select value={newStatus} onChange={(e) => setNewStatus(e.target.value as PollStatus)}>
            <option value="published">Open</option>
            <option value="draft">Draft</option>
          </select>
        </label>
        <h3>Answers (2 to 10, use ↑ ↓ to reorder)</h3>
        {optionRows(newOptions, setNewOptions)}
        <p>An image URL is optional per answer — it must start with http://, https://, or /.</p>
        <button type="button" className="btn-primary" disabled={busy || newQuestion.trim() === ""} onClick={() => void createPoll()}>
          Create poll
        </button>
      </Card>

      {selected !== null && (
        <Card title={`Results: ${selected.question}`}>
          <p>
            Poll number {selected.id} · {pollStatusLabel(selected.status)} · {pollChoiceLabel(selected.choice)} · {pollVisibilityLabel(selected.resultsVisibility)}
            {selected.allowChange ? " · votes can be changed" : ""}{" "}
            <button type="button" onClick={() => void downloadCsv(selected)}>Export CSV</button>
          </p>
          <p>
            Put it in a post or page: <code>{pollShortcode(selected.id)}</code><br />
            As a Writer block: <code>{pollBlockComment(selected.id)}</code>
          </p>
          {results === null ? (
            <EmptyState>No results yet.</EmptyState>
          ) : (
            <div>
              <p>{formatVoteCount(results.totalBallots)} in total{selected.choice === "multiple" ? " (people could pick more than one answer, so shares can add up past 100%)" : ""}.</p>
              {results.options.map((o) => (
                <div key={o.optionId} style={{ marginBottom: 12 }}>
                  <span>{o.label} — {formatVoteCount(o.votes)} ({o.percentage.toFixed(1)}%)</span>
                  <div role="progressbar" aria-valuenow={o.percentage} aria-valuemin={0} aria-valuemax={100} aria-label={`${o.label}: ${o.percentage.toFixed(1)} percent`} style={{ height: 8, background: "#e5e7eb", borderRadius: 4, overflow: "hidden" }}>
                    <div style={{ height: "100%", width: `${o.percentage}%`, background: "#1d4ed8", borderRadius: 4, transition: "width .6s ease" }} />
                  </div>
                </div>
              ))}
            </div>
          )}
          <h3>Edit this poll</h3>
          <label>Question<input value={editQuestion} onChange={(e) => setEditQuestion(e.target.value)} maxLength={200} /></label>
          <label>Description<input value={editDescription} onChange={(e) => setEditDescription(e.target.value)} maxLength={500} /></label>
          <label>
            How many answers can one person pick?
            <select value={editChoice} onChange={(e) => setEditChoice(e.target.value as PollChoice)}>
              <option value="single">Pick one</option>
              <option value="multiple">Pick more than one</option>
            </select>
          </label>
          <label>
            <input type="checkbox" checked={editAllowChange} onChange={(e) => setEditAllowChange(e.target.checked)} /> Let people change their vote
          </label>
          <label>
            Who sees the results?
            <select value={editVisibility} onChange={(e) => setEditVisibility(e.target.value as PollResultsVisibility)}>
              <option value="after_vote">After voting</option>
              <option value="always">Everyone, right away</option>
              <option value="after_close">Once voting closes</option>
            </select>
          </label>
          <label>End date<input type="date" value={editEndsAt} onChange={(e) => setEditEndsAt(e.target.value)} /></label>
          <label>
            <input type="checkbox" checked={replaceOptions} onChange={(e) => setReplaceOptions(e.target.checked)} /> Replace the answers (clears every vote on this poll)
          </label>
          {replaceOptions && optionRows(editOptions, setEditOptions)}
          <button type="button" className="btn-primary" disabled={busy} onClick={() => void saveEdit()}>
            Save changes
          </button>{" "}
          <button type="button" onClick={() => void toggleClose(selected)}>
            {pollIsClosed(selected) ? "Reopen voting" : "Close voting"}
          </button>
        </Card>
      )}
    </div>
  );
}

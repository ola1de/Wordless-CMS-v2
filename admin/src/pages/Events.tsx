/**
 * Events & Bookings (WORDLESS v3, Package B — new-plugins builder #1).
 *
 * Events with dates, venues and capacity; calendar slots for
 * appointments; bookings with a human reference (EVT-2026-000123);
 * reminder mails through the kernel mail service. A cancelled
 * booking frees its place. All numbers on this page are live counts
 * from the database.
 */
import { useCallback, useEffect, useState } from "react";
import { api } from "../lib/api";
import type { EventBooking, EventSlot, WordlessEvent } from "../lib/types";
import { EmptyState, ErrorBox, Spinner } from "../components/ui";
import { Card } from "../components/elements";

function toIso(local: string): string {
  return local === "" ? "" : `${local}:00.000Z`;
}

export function EventsPage(): React.ReactElement {
  const [events, setEvents] = useState<WordlessEvent[]>([]);
  const [selected, setSelected] = useState<WordlessEvent | null>(null);
  const [slots, setSlots] = useState<EventSlot[]>([]);
  const [bookings, setBookings] = useState<EventBooking[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);

  const [newTitle, setNewTitle] = useState("");
  const [newVenue, setNewVenue] = useState("");
  const [newStarts, setNewStarts] = useState("");
  const [newEnds, setNewEnds] = useState("");
  const [newCapacity, setNewCapacity] = useState("");
  const [newDesc, setNewDesc] = useState("");
  const [slotStarts, setSlotStarts] = useState("");
  const [slotEnds, setSlotEnds] = useState("");
  const [slotCapacity, setSlotCapacity] = useState("");

  const load = useCallback(async () => {
    try {
      const r = await api.listEvents();
      setEvents(r.events);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to load events.");
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const selectEvent = useCallback(async (event: WordlessEvent) => {
    setSelected(event);
    try {
      const [sl, bk] = await Promise.all([
        api.listEventSlots(event.id),
        api.listEventBookings(event.id),
      ]);
      setSlots(sl.slots);
      setBookings(bk.bookings);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to load event detail.");
    }
  }, []);

  const createEvent = async (): Promise<void> => {
    if (newTitle.trim() === "" || newStarts === "") return;
    setBusy(true);
    try {
      const event = await api.createEvent({
        title: newTitle.trim(),
        venue: newVenue.trim(),
        startsAt: toIso(newStarts),
        endsAt: newEnds === "" ? undefined : toIso(newEnds),
        capacity: newCapacity === "" ? -1 : Number(newCapacity),
        description: newDesc.trim(),
        status: "published",
      });
      setNewTitle("");
      setNewVenue("");
      setNewStarts("");
      setNewEnds("");
      setNewCapacity("");
      setNewDesc("");
      setNotice(`Event “${event.title}” published at /events/${event.slug}.`);
      await load();
      await selectEvent(event);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to create event.");
    } finally {
      setBusy(false);
    }
  };

  const createSlot = async (): Promise<void> => {
    if (!selected || slotStarts === "") return;
    setBusy(true);
    try {
      await api.createEventSlot(selected.id, {
        startsAt: toIso(slotStarts),
        endsAt: slotEnds === "" ? undefined : toIso(slotEnds),
        capacity: slotCapacity === "" ? -1 : Number(slotCapacity),
      });
      setSlotStarts("");
      setSlotEnds("");
      setSlotCapacity("");
      await selectEvent(selected);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to create slot.");
    } finally {
      setBusy(false);
    }
  };

  const remind = async (): Promise<void> => {
    if (!selected) return;
    setBusy(true);
    try {
      const r = await api.remindEventBookings(selected.id);
      setNotice(`${r.reminders} reminder${r.reminders === 1 ? "" : "s"} — ${r.delivered} delivered, ${r.queued} queued in Mail.`);
      await selectEvent(selected);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to send reminders.");
    } finally {
      setBusy(false);
    }
  };

  const cancelBooking = async (bookingId: number): Promise<void> => {
    if (!selected) return;
    try {
      await api.cancelEventBooking(bookingId);
      await selectEvent(selected);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to cancel booking.");
    }
  };

  if (loading) return <Spinner />;
  const confirmed = bookings.filter((b) => b.status === "confirmed").length;

  return (
    <div>
      <h1>Events &amp; Bookings</h1>
      <p>Events with dates, venues and capacity; time slots for appointments; bookings with a reference. Reminder and confirmation mails go through the kernel mail service.</p>
      {error !== null && <ErrorBox message={error} onDismiss={() => setError(null)} />}
      {notice !== null && <p role="status">{notice}</p>}

      <Card title="Events">
        {events.length === 0 ? (
          <EmptyState>No events yet — create your first one below.</EmptyState>
        ) : (
          <table>
            <thead><tr><th>Title</th><th>Starts</th><th>Venue</th><th>Capacity</th><th>Status</th><th></th></tr></thead>
            <tbody>
              {events.map((e) => (
                <tr key={e.id}>
                  <td>{e.title}</td>
                  <td>{e.startsAt.slice(0, 16).replace("T", " ")}</td>
                  <td>{e.venue}</td>
                  <td>{e.capacity < 0 ? "Unlimited" : e.capacity}</td>
                  <td>{e.status}</td>
                  <td>
                    <button type="button" onClick={() => void selectEvent(e)}>Bookings</button>{" "}
                    <a href={`/events/${encodeURIComponent(e.slug)}`} target="_blank" rel="noreferrer">View</a>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </Card>

      <Card title="New event">
        <label>Title<input value={newTitle} onChange={(e) => setNewTitle(e.target.value)} maxLength={160} placeholder="Christmas Carol Night" /></label>
        <label>Venue<input value={newVenue} onChange={(e) => setNewVenue(e.target.value)} maxLength={200} placeholder="Main Hall, Ado-Ekiti" /></label>
        <label>Starts<input value={newStarts} onChange={(e) => setNewStarts(e.target.value)} type="datetime-local" /></label>
        <label>Ends<input value={newEnds} onChange={(e) => setNewEnds(e.target.value)} type="datetime-local" /></label>
        <label>Capacity (blank = unlimited)<input value={newCapacity} onChange={(e) => setNewCapacity(e.target.value)} type="number" min={1} /></label>
        <label>Description<textarea value={newDesc} onChange={(e) => setNewDesc(e.target.value)} rows={3} /></label>
        <button type="button" className="btn-primary" disabled={busy || newTitle.trim() === "" || newStarts === ""} onClick={() => void createEvent()}>
          Create and publish event
        </button>
      </Card>

      {selected !== null && (
        <Card title={`Bookings: ${selected.title}`}>
          <p>
            {confirmed} confirmed booking{confirmed === 1 ? "" : "s"}
            {selected.capacity >= 0 ? ` of ${selected.capacity} places` : " (unlimited places)"} ·{" "}
            <a href={`/events/${encodeURIComponent(selected.slug)}`} target="_blank" rel="noreferrer">Public page</a>
          </p>
          <h3>Time slots</h3>
          {slots.length === 0 ? (
            <EmptyState>No slots yet — bookings go to the event itself. Add slots for appointment-style booking.</EmptyState>
          ) : (
            <table>
              <thead><tr><th>Starts</th><th>Ends</th><th>Capacity</th><th>Booked</th><th></th></tr></thead>
              <tbody>
                {slots.map((s) => (
                  <tr key={s.id}>
                    <td>{s.startsAt.slice(0, 16).replace("T", " ")}</td>
                    <td>{s.endsAt === "" ? "—" : s.endsAt.slice(0, 16).replace("T", " ")}</td>
                    <td>{s.capacity < 0 ? "Unlimited" : s.capacity}</td>
                    <td>{s.booked ?? 0}</td>
                    <td><button type="button" onClick={async () => { await api.deleteEventSlot(s.id); await selectEvent(selected); }}>Delete</button></td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
          <label>Slot starts<input value={slotStarts} onChange={(e) => setSlotStarts(e.target.value)} type="datetime-local" /></label>
          <label>Slot ends<input value={slotEnds} onChange={(e) => setSlotEnds(e.target.value)} type="datetime-local" /></label>
          <label>Slot capacity (blank = unlimited)<input value={slotCapacity} onChange={(e) => setSlotCapacity(e.target.value)} type="number" min={1} /></label>
          <button type="button" className="btn-primary" disabled={busy || slotStarts === ""} onClick={() => void createSlot()}>
            Add slot
          </button>

          <h3>Bookings</h3>
          <button type="button" disabled={busy || confirmed === 0} onClick={() => void remind()}>
            Send reminders to confirmed bookings
          </button>
          {bookings.length === 0 ? (
            <EmptyState>No bookings yet.</EmptyState>
          ) : (
            <table>
              <thead><tr><th>Reference</th><th>Name</th><th>Email</th><th>Phone</th><th>Status</th><th>Reminder</th><th></th></tr></thead>
              <tbody>
                {bookings.map((b) => (
                  <tr key={b.id}>
                    <td>{b.reference}</td><td>{b.name}</td><td>{b.email}</td><td>{b.phone}</td>
                    <td>{b.status}</td><td>{b.reminderSent ? "Sent" : "Not sent"}</td>
                    <td>{b.status === "confirmed" && <button type="button" onClick={() => void cancelBooking(b.id)}>Cancel</button>}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </Card>
      )}
    </div>
  );
}

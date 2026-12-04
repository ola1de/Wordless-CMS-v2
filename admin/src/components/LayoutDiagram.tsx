/**
 * LayoutDiagram — the live layout diagram (05 §10).
 *
 * Generated from the resolved layout, never hand-drawn: header,
 * hero, body (content + sidebar), after-content, footer. Each box is
 * labelled with its region name; the body row shows the content /
 * sidebar column split, and the width label sits under the diagram.
 * The same component renders the picker diagram in Writer Studio and
 * the theme-page diagrams, so they cannot drift apart.
 */
import type { LayoutDiagram as Diagram } from "../lib/layouts";

export function LayoutDiagram({ diagram }: { diagram: Diagram }): React.ReactElement {
  return (
    <div className="layout-diagram" aria-label={`Layout diagram for ${diagram.layout}`}>
      {diagram.rows.map((row, i) => (
        <div key={i} className="layout-diagram-row">
          {row.cells.map((cell) => (
            <div
              key={cell.region}
              className={`layout-diagram-cell layout-diagram-cell--${cell.region}`}
              style={{ flexGrow: cell.span, flexBasis: 0 }}
              title={`${cell.label} — spans ${cell.span} of ${diagram.columns} columns`}
            >
              {cell.label}
            </div>
          ))}
        </div>
      ))}
      <p className="muted" style={{ margin: "6px 0 0", fontSize: 13 }}>
        {diagram.width} · {diagram.columns} columns · sidebar below content on phones
      </p>
    </div>
  );
}

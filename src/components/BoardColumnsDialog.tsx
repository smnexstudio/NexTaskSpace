// A project's board columns (⋯ › Board columns…): rename the stages' own
// columns, and add, rename, order or remove columns of its own. Each custom
// column sits inside a stage, so the WIP limit, Today and History still know
// what it means.
import { Fragment, useEffect, useState } from "react";
import { api } from "../api";
import type { BoardSetup } from "../bindings/BoardSetup";
import type { TicketStatus } from "../bindings/TicketStatus";
import { BOARD_STATUSES, STATUS_COLOR, STATUS_LABEL } from "../lib/format";
import { invalidateData, useBoardColumns } from "../store/queries";
import { toastError } from "../store/toast";
import { Modal } from "./Dialog";
import { Icon } from "./Icon";

const CUSTOM_STAGES: TicketStatus[] = ["todo", "in_progress", "review"];
const MAX_COLUMNS = 12;
const MAX_NAME = 40;

interface Draft {
  /** Unset for a column added in this dialog. */
  id?: string;
  /** For React keys of new rows. */
  key: string;
  stage: TicketStatus;
  name: string;
}

const defaultName = (s: TicketStatus) => (s === "done" ? "Done this week" : STATUS_LABEL[s]);

function draftOf(setup: BoardSetup | undefined): { names: Record<string, string>; cols: Draft[] } {
  const names: Record<string, string> = {};
  for (const s of BOARD_STATUSES) names[s] = setup?.stage_names[s] ?? "";
  return { names, cols: (setup?.columns ?? []).map((c) => ({ id: c.id, key: c.id, stage: c.stage, name: c.name })) };
}

let added = 0;

export function BoardColumnsDialog({ projectId, projectName, onClose }: { projectId: string; projectName: string; onClose: () => void }) {
  const setup = useBoardColumns(projectId);
  const [names, setNames] = useState<Record<string, string>>({});
  const [cols, setCols] = useState<Draft[]>([]);
  const [loaded, setLoaded] = useState(false);
  const [busy, setBusy] = useState(false);
  const [tried, setTried] = useState(false);

  useEffect(() => {
    if (loaded || !setup.isSuccess) return;
    const d = draftOf(setup.data);
    setNames(d.names);
    setCols(d.cols);
    setLoaded(true);
  }, [loaded, setup.isSuccess, setup.data]);

  const blank = cols.some((c) => !c.name.trim());
  const lower = [
    ...BOARD_STATUSES.map((s) => (names[s]?.trim() || defaultName(s)).toLowerCase()),
    ...cols.map((c) => c.name.trim().toLowerCase()),
  ].filter(Boolean);
  const twice = lower.find((n, i) => lower.indexOf(n) !== i);

  function patch(key: string, p: Partial<Draft>) {
    setCols((list) => list.map((c) => (c.key === key ? { ...c, ...p } : c)));
  }

  /** Moves a column up or down among the columns of its stage. */
  function shift(key: string, by: -1 | 1) {
    setCols((list) => {
      const i = list.findIndex((c) => c.key === key);
      const same = list.map((c, j) => (c.stage === list[i].stage ? j : -1)).filter((j) => j >= 0);
      const j = same[same.indexOf(i) + by];
      if (j === undefined) return list;
      const next = [...list];
      [next[i], next[j]] = [next[j], next[i]];
      return next;
    });
  }

  function add() {
    added += 1;
    setCols((list) => [...list, { key: `new-${added}`, stage: "in_progress", name: "" }]);
    setTimeout(() => document.querySelector<HTMLInputElement>(`[data-col="new-${added}"]`)?.focus(), 0);
  }

  async function save() {
    setTried(true);
    if (blank || twice) return;
    setBusy(true);
    try {
      const stage_names: Record<string, string> = {};
      for (const s of BOARD_STATUSES) {
        const n = names[s]?.trim();
        if (n && n !== defaultName(s)) stage_names[s] = n;
      }
      await api.saveBoardColumns(projectId, {
        stage_names,
        columns: cols.map((c) => ({ id: c.id, stage: c.stage, name: c.name.trim() })),
      });
      invalidateData();
      onClose();
    } catch (e) {
      toastError(e);
    } finally {
      setBusy(false);
    }
  }

  // Saved columns that go, or change stage, hand their tasks to the stage's own column.
  const emptying = (setup.data?.columns ?? []).some((c) => cols.find((d) => d.id === c.id)?.stage !== c.stage);

  return (
    <Modal title="Board columns" onClose={onClose} width={600}>
      <div className="modal-body">
        <div className="modal-title">Board columns</div>
        <p className="muted" style={{ margin: 0, fontSize: 13 }}>
          Columns for {projectName}. The four stages are fixed: you can only rename them. A custom column you add sits inside Ready, In progress or Review, so limits and History still work.
        </p>
        <ul className="bcols" aria-label="Columns">
          {BOARD_STATUSES.map((stage) => (
            <Fragment key={stage}>
              <li className="bcol-row bcol-stage">
                <span className="dot" style={{ background: STATUS_COLOR[stage] }} aria-hidden="true" />
                <input
                  className="input input-sm"
                  aria-label={`Name of the ${defaultName(stage)} column`}
                  placeholder={defaultName(stage)}
                  value={names[stage] ?? ""}
                  maxLength={MAX_NAME}
                  onChange={(e) => setNames((n) => ({ ...n, [stage]: e.target.value }))}
                />
                <span className="chip">Stage · rename only</span>
                <span />
              </li>
              {cols
                .filter((c) => c.stage === stage)
                .map((c, i, same) => (
                  <li key={c.key} className="bcol-row bcol-custom">
                    <span className="bcol-move">
                      <button
                        type="button"
                        className="btn btn-ghost btn-sm btn-icon"
                        aria-label={`Move ${c.name || "column"} up`}
                        disabled={i === 0}
                        onClick={() => shift(c.key, -1)}
                      >
                        ↑
                      </button>
                      <button
                        type="button"
                        className="btn btn-ghost btn-sm btn-icon"
                        aria-label={`Move ${c.name || "column"} down`}
                        disabled={i === same.length - 1}
                        onClick={() => shift(c.key, 1)}
                      >
                        ↓
                      </button>
                    </span>
                    <input
                      className="input input-sm"
                      aria-label="Column name"
                      aria-invalid={tried && !c.name.trim()}
                      placeholder="Column name"
                      data-col={c.key}
                      value={c.name}
                      maxLength={MAX_NAME}
                      onChange={(e) => patch(c.key, { name: e.target.value })}
                    />
                    <select
                      className="input input-sm"
                      aria-label={`Stage that holds ${c.name || "the new column"}`}
                      value={c.stage}
                      onChange={(e) => patch(c.key, { stage: e.target.value as TicketStatus })}
                    >
                      {CUSTOM_STAGES.map((s) => (
                        <option key={s} value={s}>
                          Inside {STATUS_LABEL[s]}
                        </option>
                      ))}
                    </select>
                    <button
                      type="button"
                      className="btn btn-ghost btn-sm btn-icon"
                      aria-label={`Remove ${c.name || "the new column"}`}
                      onClick={() => setCols((list) => list.filter((x) => x.key !== c.key))}
                    >
                      <Icon name="close" small />
                    </button>
                  </li>
                ))}
            </Fragment>
          ))}
        </ul>
        <button type="button" className="btn btn-sm" style={{ alignSelf: "flex-start" }} disabled={cols.length >= MAX_COLUMNS} onClick={add}>
          <Icon name="plus" small /> Add column
        </button>
        {tried && blank && (
          <p className="field-error" role="alert">
            Give every column a name.
          </p>
        )}
        {tried && !blank && twice && (
          <p className="field-error" role="alert">
            Two columns are called {twice}. Give each a different name.
          </p>
        )}
        {emptying && (
          <p className="faint" style={{ margin: 0, fontSize: 12 }}>
            Tasks in a removed column, or in one moved to another stage, go to their stage&apos;s own column.
          </p>
        )}
      </div>
      <div className="modal-foot">
        <button type="button" className="btn btn-sm" onClick={onClose}>
          Cancel
        </button>
        <button type="button" className="btn btn-sm btn-primary" disabled={busy || !loaded} onClick={() => void save()}>
          Save
        </button>
      </div>
    </Modal>
  );
}

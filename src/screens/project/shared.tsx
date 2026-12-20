// Helpers the project pages share.
import type { ProjectWithStats } from "../../bindings/ProjectWithStats";
import { EmptyState } from "../../components/EmptyState";
import { useNav } from "../../store/nav";
import { useProjects } from "../../store/queries";

export function useProject(id: string): { p?: ProjectWithStats; missing: boolean } {
  const q = useProjects();
  const p = q.data?.find((x) => x.project.id === id);
  return { p, missing: q.isSuccess && !p };
}

export function Missing() {
  const go = useNav((s) => s.go);
  return (
    <div className="page">
      <EmptyState icon="board" title="Project not found">
        It may have been deleted.{" "}
        <button type="button" className="link-btn" onClick={() => go({ name: "today" })}>
          Go to Today
        </button>
      </EmptyState>
    </div>
  );
}

export const pct = (done: number, total: number) => `${total > 0 ? Math.round((done / total) * 100) : 0}%`;

/**
 * An activity line without its task key, which already shows in the key
 * column: "commented on WEB-58" reads "commented", "created WEB-58 Fix it"
 * reads "created “Fix it”", "moved WEB-23 to Done" reads "moved to Done".
 */
export function withoutKey(summary: string, key: string | null | undefined): string {
  if (!key) return summary;
  if (summary === `moved a task to ${key}`) return "moved here from another project";
  const created = `created ${key} `;
  if (summary.startsWith(created)) return `created “${summary.slice(created.length)}”`;
  return summary
    .replace(new RegExp(` (?:on|from|to) ${key.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}$`), "")
    .split(` ${key}`)
    .join("")
    .trim();
}

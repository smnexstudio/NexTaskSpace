// Moving tickets between statuses, with the WIP-limit confirmation.
import { api, ApiError } from "../api";
import type { TicketStatus } from "../bindings/TicketStatus";
import type { TicketSummary } from "../bindings/TicketSummary";
import { confirmDialog, promptDialog } from "../components/Dialog";
import { invalidateData } from "../store/queries";
import { toastError } from "../store/toast";
import { STATUS_LABEL } from "./format";

/**
 * Cancels a ticket after asking why (the reason is optional). Returns null
 * if the person backed out.
 */
export async function cancelTicket(ticket: Pick<TicketSummary, "id" | "key">): Promise<TicketSummary | null> {
  const reason = await promptDialog({
    title: `Cancel ${ticket.key}?`,
    label: "Reason (optional)",
    confirmLabel: "Cancel task",
    maxLength: 200,
    optional: true,
  });
  if (reason === null) return null;
  try {
    const t = await api.moveTicket({ id: ticket.id, status: "cancelled", reason: reason.trim() || undefined });
    invalidateData();
    return t;
  } catch (e) {
    toastError(e);
    return null;
  }
}

/**
 * Changes why a cancelled ticket was cancelled. An empty answer clears the
 * reason; backing out changes nothing.
 */
export async function editCancelReason(ticket: Pick<TicketSummary, "id" | "key" | "cancel_reason">): Promise<void> {
  const reason = await promptDialog({
    title: `Why was ${ticket.key} cancelled?`,
    label: "Reason (optional)",
    confirmLabel: "Save",
    initial: ticket.cancel_reason ?? "",
    maxLength: 200,
    optional: true,
  });
  if (reason === null || reason === (ticket.cancel_reason ?? "")) return;
  try {
    await api.updateTicket(ticket.id, { cancel_reason: reason || null });
    invalidateData();
  } catch (e) {
    toastError(e);
  }
}

/**
 * Moves a ticket. If the global WIP limit is reached, asks the person first
 * and retries with their confirmation. Returns the updated ticket, or null if
 * they cancelled or the move failed (the error is shown as a toast).
 * `columnId` is a custom board column, or "" for the status's own column;
 * left out, the board keeps the column when the status stays.
 */
export async function moveTicket(
  ticket: Pick<TicketSummary, "id" | "key">,
  status: TicketStatus,
  position?: number,
  columnId?: string,
): Promise<TicketSummary | null> {
  try {
    const t = await api.moveTicket({ id: ticket.id, status, position, board_column_id: columnId });
    invalidateData();
    return t;
  } catch (e) {
    if (e instanceof ApiError && e.code === "wip_limit") {
      const ok = await confirmDialog({
        title: "Over the WIP limit",
        body: `${e.message} Move ${ticket.key} to ${STATUS_LABEL[status]} anyway?`,
        confirmLabel: "Move anyway",
      });
      if (!ok) return null;
      try {
        const t = await api.moveTicket({
          id: ticket.id,
          status,
          position,
          board_column_id: columnId,
          confirm_over_wip: true,
        });
        invalidateData();
        return t;
      } catch (e2) {
        toastError(e2);
        return null;
      }
    }
    toastError(e);
    return null;
  }
}

// "Updated by Claude just now" for about ten seconds after someone other
// than the person changed a ticket.
import { actorLabel } from "../screens/TicketHistory";
import { useRecentChange } from "../store/live";

export function UpdatedBadge({ ticketId, small }: { ticketId: string; small?: boolean }) {
  const r = useRecentChange(ticketId);
  if (!r) return null;
  return (
    <span className={small ? "chip chip-info chip-xs updated-badge" : "chip chip-info updated-badge"} role="status">
      Updated by {actorLabel(r.actor)} just now
    </span>
  );
}

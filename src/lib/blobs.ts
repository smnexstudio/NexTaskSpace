// Attachment bytes: image downscaling before upload, raw uploads over IPC,
// and URLs for stored blobs (served by the app's nts:// protocol).
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { toApiError } from "../api";
import type { Attachment } from "../bindings/Attachment";

export const MAX_IMAGE_SIDE = 1920;
export const MAX_ATTACHMENT_BYTES = 25 * 1024 * 1024;

/** URL for a stored blob, for <img src>. */
export function blobUrl(sha256: string): string {
  try {
    return convertFileSrc(sha256, "nts");
  } catch {
    // Outside Tauri (tests): a stable placeholder.
    return `nts://localhost/${sha256}`;
  }
}

export interface PreparedFile {
  bytes: Uint8Array;
  name: string;
  mime: string;
  width?: number;
  height?: number;
}

function renameExt(name: string, ext: string): string {
  const dot = name.lastIndexOf(".");
  return `${dot > 0 ? name.slice(0, dot) : name || "image"}.${ext}`;
}

function canvasBlob(canvas: HTMLCanvasElement, type: string, quality: number): Promise<Blob | null> {
  return new Promise((resolve) => canvas.toBlob(resolve, type, quality));
}

/**
 * Images are scaled to at most 1920 px on the long side and stored as WebP
 * (quality 0.8), unless `keepOriginal` is set. GIFs keep their animation.
 * Other files pass through unchanged.
 */
export async function prepareFile(file: File, keepOriginal: boolean): Promise<PreparedFile> {
  const original = new Uint8Array(await file.arrayBuffer());
  const base: PreparedFile = {
    bytes: original,
    name: file.name || "file",
    mime: file.type || "application/octet-stream",
  };
  if (!file.type.startsWith("image/") || file.type === "image/svg+xml") return base;
  let bmp: ImageBitmap;
  try {
    bmp = await createImageBitmap(file);
  } catch {
    return base;
  }
  const { width, height } = bmp;
  if (keepOriginal || file.type === "image/gif") {
    bmp.close();
    return { ...base, width, height };
  }
  const scale = Math.min(1, MAX_IMAGE_SIDE / Math.max(width, height));
  const w = Math.max(1, Math.round(width * scale));
  const h = Math.max(1, Math.round(height * scale));
  const canvas = document.createElement("canvas");
  canvas.width = w;
  canvas.height = h;
  const ctx = canvas.getContext("2d");
  if (!ctx) {
    bmp.close();
    return { ...base, width, height };
  }
  ctx.drawImage(bmp, 0, 0, w, h);
  bmp.close();
  const webp = await canvasBlob(canvas, "image/webp", 0.8);
  // Keep the original when re-encoding doesn't help (already small, or WebP unsupported).
  if (!webp || webp.type !== "image/webp" || (scale === 1 && webp.size >= original.byteLength)) {
    return { ...base, width, height };
  }
  return {
    bytes: new Uint8Array(await webp.arrayBuffer()),
    name: renameExt(base.name, "webp"),
    mime: "image/webp",
    width: w,
    height: h,
  };
}

/** Uploads prepared bytes as an attachment of the ticket. */
export async function uploadFile(ticketId: string, f: PreparedFile): Promise<Attachment> {
  if (f.bytes.byteLength > MAX_ATTACHMENT_BYTES) {
    throw toApiError({ code: "validation", message: "Files over 25 MB can't be attached" });
  }
  const headers: Record<string, string> = {
    "x-ticket-id": encodeURIComponent(ticketId),
    "x-filename": encodeURIComponent(f.name),
    "x-mime": encodeURIComponent(f.mime),
  };
  if (f.width) headers["x-width"] = String(f.width);
  if (f.height) headers["x-height"] = String(f.height);
  try {
    return await invoke<Attachment>("upload_attachment", f.bytes, { headers });
  } catch (e) {
    throw toApiError(e);
  }
}

export function formatBytes(n: number): string {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${Math.round(n / 1024)} KB`;
  return `${(n / 1024 / 1024).toFixed(1)} MB`;
}

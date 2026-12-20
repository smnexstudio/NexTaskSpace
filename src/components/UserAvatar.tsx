// Your avatar: the profile picture from Settings › General, or the first
// letter of your name. Shown in the sidebar, the account menu and on your
// comments.
import { useProfilePicture } from "../store/queries";

export function UserAvatar({ name, large }: { name: string; large?: boolean }) {
  const picture = useProfilePicture().data;
  const cls = large ? "av av-lg" : "av";
  if (picture) return <img className={`${cls} av-img`} src={picture} alt="" aria-hidden="true" />;
  return (
    <span className={cls} style={{ background: "var(--accent)" }} aria-hidden="true">
      {name.trim().charAt(0).toUpperCase() || "?"}
    </span>
  );
}

/** Largest side of the saved picture, in pixels. */
export const PICTURE_SIZE = 128;

/**
 * Reads an image file and returns a small square JPEG data URL, cropped to
 * the centre, for the profile picture.
 */
export async function resizePicture(file: Blob, size = PICTURE_SIZE): Promise<string> {
  const url = URL.createObjectURL(file);
  try {
    const img = await new Promise<HTMLImageElement>((resolve, reject) => {
      const i = new Image();
      i.onload = () => resolve(i);
      i.onerror = () => reject(new Error("That file is not a picture this app can read."));
      i.src = url;
    });
    const side = Math.min(img.naturalWidth, img.naturalHeight);
    if (!side) throw new Error("That picture is empty.");
    const canvas = document.createElement("canvas");
    canvas.width = size;
    canvas.height = size;
    const ctx = canvas.getContext("2d");
    if (!ctx) throw new Error("Could not resize the picture.");
    ctx.drawImage(img, (img.naturalWidth - side) / 2, (img.naturalHeight - side) / 2, side, side, 0, 0, size, size);
    return canvas.toDataURL("image/jpeg", 0.85);
  } finally {
    URL.revokeObjectURL(url);
  }
}

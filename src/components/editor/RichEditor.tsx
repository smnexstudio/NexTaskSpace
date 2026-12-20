// Rich-text editor for descriptions and comments (TipTap). Documents are
// stored as TipTap JSON. Images are stored as attachments and referenced by
// their sha256, so a document never embeds image bytes.
import { CodeBlockLowlight } from "@tiptap/extension-code-block-lowlight";
import Image from "@tiptap/extension-image";
import { TaskItem, TaskList } from "@tiptap/extension-list";
import { TableKit } from "@tiptap/extension-table";
import { Placeholder } from "@tiptap/extensions";
import { EditorContent, useEditor, useEditorState, type Editor, type JSONContent } from "@tiptap/react";
import StarterKit from "@tiptap/starter-kit";
import bash from "highlight.js/lib/languages/bash";
import css from "highlight.js/lib/languages/css";
import go from "highlight.js/lib/languages/go";
import java from "highlight.js/lib/languages/java";
import javascript from "highlight.js/lib/languages/javascript";
import json from "highlight.js/lib/languages/json";
import kotlin from "highlight.js/lib/languages/kotlin";
import markdown from "highlight.js/lib/languages/markdown";
import python from "highlight.js/lib/languages/python";
import rust from "highlight.js/lib/languages/rust";
import sql from "highlight.js/lib/languages/sql";
import swift from "highlight.js/lib/languages/swift";
import typescript from "highlight.js/lib/languages/typescript";
import xml from "highlight.js/lib/languages/xml";
import yaml from "highlight.js/lib/languages/yaml";
import { createLowlight } from "lowlight";
import { useEffect, useRef } from "react";
import { blobUrl, prepareFile, uploadFile } from "../../lib/blobs";
import { invalidateData, useSettings } from "../../store/queries";
import { toastError } from "../../store/toast";
import { Icon } from "../Icon";

const lowlight = createLowlight({
  bash,
  css,
  go,
  java,
  javascript,
  json,
  kotlin,
  markdown,
  python,
  rust,
  sql,
  swift,
  typescript,
  xml,
  yaml,
});

/** Image node that points at a stored attachment by sha256. */
export const NtsImage = Image.extend({
  addAttributes() {
    return {
      ...this.parent?.(),
      sha256: {
        default: null,
        parseHTML: (el: HTMLElement) => el.getAttribute("data-sha256"),
        renderHTML: (attrs: { sha256?: string | null }) =>
          attrs.sha256 ? { "data-sha256": attrs.sha256, src: blobUrl(attrs.sha256) } : {},
      },
    };
  },
  // Inline, so an image can sit in a paragraph or list item, as in Markdown.
}).configure({ inline: true, allowBase64: false });

export function parseDoc(json: string | null | undefined): JSONContent | string {
  if (!json) return "";
  try {
    return JSON.parse(json) as JSONContent;
  } catch {
    return "";
  }
}

/** Serialised document, or null when it is empty. */
export function serialize(editor: Editor): string | null {
  return editor.isEmpty ? null : JSON.stringify(editor.getJSON());
}

async function insertFiles(editor: Editor, ticketId: string, files: File[], keepOriginal: boolean, pos?: number) {
  for (const file of files) {
    try {
      const prepared = await prepareFile(file, keepOriginal);
      const a = await uploadFile(ticketId, prepared);
      if (a.mime.startsWith("image/")) {
        const node = { type: "image", attrs: { sha256: a.sha256, alt: a.filename } };
        if (pos !== undefined) editor.chain().focus().insertContentAt(pos, node).run();
        else editor.chain().focus().insertContent(node).run();
      }
      invalidateData();
    } catch (e) {
      toastError(e);
    }
  }
}

function filesFrom(list: DataTransfer | null): File[] {
  return list ? Array.from(list.files) : [];
}

export interface RichEditorProps {
  ticketId: string;
  value: string | null;
  onChange?: (json: string | null) => void;
  onBlur?: () => void;
  /** Ctrl+Enter. */
  onSubmit?: () => void;
  editable?: boolean;
  compact?: boolean;
  placeholder?: string;
  label: string;
  autoFocus?: boolean;
}

export function RichEditor({
  ticketId,
  value,
  onChange,
  onBlur,
  onSubmit,
  editable = true,
  compact = false,
  placeholder,
  label,
  autoFocus,
}: RichEditorProps) {
  const keepOriginal = useSettings().data?.keep_original_images ?? false;
  const lastEmitted = useRef<string | null>(value);
  // Handlers change every render; the editor reads them through refs.
  const cb = useRef({ onChange, onBlur, onSubmit, keepOriginal, ticketId });
  cb.current = { onChange, onBlur, onSubmit, keepOriginal, ticketId };

  const editor = useEditor({
    editable,
    autofocus: autoFocus ? "end" : false,
    content: parseDoc(value),
    extensions: [
      StarterKit.configure({ codeBlock: false, link: { openOnClick: false, autolink: true } }),
      CodeBlockLowlight.configure({ lowlight }),
      TaskList,
      TaskItem.configure({ nested: true }),
      TableKit.configure({ table: { resizable: false } }),
      NtsImage,
      Placeholder.configure({ placeholder: placeholder ?? "" }),
    ],
    editorProps: {
      attributes: {
        class: compact ? "prose prose-compact" : "prose",
        "aria-label": label,
        role: "textbox",
        "aria-multiline": "true",
      },
      handlePaste: (_view, event) => {
        const files = filesFrom(event.clipboardData).filter((f) => f.type.startsWith("image/"));
        if (!files.length || !editorRef.current) return false;
        event.preventDefault();
        void insertFiles(editorRef.current, cb.current.ticketId, files, cb.current.keepOriginal);
        return true;
      },
      handleDrop: (view, event) => {
        const files = filesFrom(event.dataTransfer);
        if (!files.length || !editorRef.current) return false;
        event.preventDefault();
        const pos = view.posAtCoords({ left: event.clientX, top: event.clientY })?.pos;
        void insertFiles(editorRef.current, cb.current.ticketId, files, cb.current.keepOriginal, pos);
        return true;
      },
      handleKeyDown: (_view, event) => {
        if (event.key === "Enter" && (event.ctrlKey || event.metaKey) && cb.current.onSubmit) {
          event.preventDefault();
          cb.current.onSubmit();
          return true;
        }
        return false;
      },
    },
    onUpdate: ({ editor: ed }) => {
      const json = serialize(ed);
      lastEmitted.current = json;
      cb.current.onChange?.(json);
    },
    onBlur: () => cb.current.onBlur?.(),
  });
  const editorRef = useRef<Editor | null>(null);
  editorRef.current = editor;

  // Outside changes (an agent edited the description) replace the content,
  // but never while the person is typing.
  useEffect(() => {
    if (!editor || editor.isFocused || value === lastEmitted.current) return;
    lastEmitted.current = value;
    editor.commands.setContent(parseDoc(value), { emitUpdate: false });
  }, [editor, value]);

  useEffect(() => {
    editor?.setEditable(editable);
  }, [editor, editable]);

  return (
    <div className={editable ? (compact ? "editor editor-compact" : "editor") : "editor editor-readonly"}>
      {editable && editor && <Toolbar editor={editor} ticketId={ticketId} keepOriginal={keepOriginal} compact={compact} />}
      <EditorContent editor={editor} />
    </div>
  );
}

function Toolbar({
  editor,
  ticketId,
  keepOriginal,
  compact,
}: {
  editor: Editor;
  ticketId: string;
  keepOriginal: boolean;
  compact: boolean;
}) {
  const fileRef = useRef<HTMLInputElement>(null);
  const s = useEditorState({
    editor,
    selector: ({ editor: e }) => ({
      bold: e.isActive("bold"),
      italic: e.isActive("italic"),
      strike: e.isActive("strike"),
      code: e.isActive("code"),
      h2: e.isActive("heading", { level: 2 }),
      h3: e.isActive("heading", { level: 3 }),
      bullet: e.isActive("bulletList"),
      ordered: e.isActive("orderedList"),
      task: e.isActive("taskList"),
      quote: e.isActive("blockquote"),
      codeBlock: e.isActive("codeBlock"),
      table: e.isActive("table"),
    }),
  });

  const btn = (label: string, text: string, on: boolean, run: () => void, cls = "") => (
    <button
      type="button"
      className={`tb-btn ${cls}`}
      aria-label={label}
      aria-pressed={on}
      title={label}
      onMouseDown={(e) => e.preventDefault()}
      onClick={run}
    >
      {text}
    </button>
  );
  const c = () => editor.chain().focus();

  return (
    <div className="toolbar" role="toolbar" aria-label="Formatting">
      {btn("Bold", "B", s.bold, () => c().toggleBold().run(), "tb-b")}
      {btn("Italic", "I", s.italic, () => c().toggleItalic().run(), "tb-i")}
      {btn("Strikethrough", "S", s.strike, () => c().toggleStrike().run(), "tb-s")}
      {btn("Inline code", "</>", s.code, () => c().toggleCode().run(), "mono")}
      <span className="tb-sep" />
      {!compact && btn("Heading", "H2", s.h2, () => c().toggleHeading({ level: 2 }).run())}
      {!compact && btn("Subheading", "H3", s.h3, () => c().toggleHeading({ level: 3 }).run())}
      {btn("Bulleted list", "• List", s.bullet, () => c().toggleBulletList().run())}
      {btn("Numbered list", "1. List", s.ordered, () => c().toggleOrderedList().run())}
      {btn("Checklist", "☐ Tasks", s.task, () => c().toggleTaskList().run())}
      {btn("Quote", "“ ”", s.quote, () => c().toggleBlockquote().run())}
      {btn("Code block", "{ }", s.codeBlock, () => c().toggleCodeBlock().run(), "mono")}
      {/* Comments get tables too, like descriptions. */}
      {btn("Table", "Table", s.table, () =>
        s.table ? c().deleteTable().run() : c().insertTable({ rows: 3, cols: 3, withHeaderRow: true }).run(),
      )}
      <span className="tb-sep" />
      <button
        type="button"
        className="tb-btn"
        aria-label="Insert image"
        title="Insert image (or paste one)"
        onMouseDown={(e) => e.preventDefault()}
        onClick={() => fileRef.current?.click()}
      >
        <Icon name="image" small />
      </button>
      <input
        ref={fileRef}
        type="file"
        accept="image/*"
        multiple
        hidden
        onChange={(e) => {
          const files = Array.from(e.target.files ?? []);
          e.target.value = "";
          void insertFiles(editor, ticketId, files, keepOriginal);
        }}
      />
    </div>
  );
}

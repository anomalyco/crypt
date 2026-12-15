import { useEffect, useRef, useState } from "react";
import { closeComposer, discardDraft, setDraft, showToast, useApp, type ReplyMode } from "../app/store";
import type { Thread } from "../model/types";
import { modKey } from "./format";
import { Icon } from "./Icon";

export function Composer({ thread, mode }: { thread: Thread; mode: ReplyMode }) {
  const index = useApp((s) => s.index);
  const draft = useApp((s) => s.drafts[thread.id] ?? "");
  const account = index.accountById.get(thread.accountId)!;
  const last = thread.messages[thread.messages.length - 1]!;
  const fromMe = last.from.email === account.address;
  const initialTo =
    mode === "forward"
      ? ""
      : mode === "replyAll"
        ? [...new Map([last.from, ...last.to, ...last.cc].filter((a) => a.email !== account.address).map((a) => [a.email, a.name])).values()].join(", ")
        : fromMe
          ? last.to.map((a) => a.name).join(", ")
          : last.from.name;
  const [to, setTo] = useState(initialTo);
  const [subject, setSubject] = useState(`${mode === "forward" ? "Fwd" : "Re"}: ${thread.subject.replace(/^(Re|Fwd): /i, "")}`);
  const [files, setFiles] = useState<string[]>([]);
  const [confirm, setConfirm] = useState(false);
  const bodyRef = useRef<HTMLTextAreaElement>(null);
  const toRef = useRef<HTMLInputElement>(null);
  const fileRef = useRef<HTMLInputElement>(null);
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    (mode === "forward" ? toRef.current : bodyRef.current)?.focus({ preventScroll: true });
    ref.current?.scrollIntoView({ block: "nearest" });
  }, [mode]);

  const send = () => showToast("Not sent. Sending isn't connected yet");

  return (
    <div
      className="card composer"
      ref={ref}
      role="group"
      aria-label={mode === "forward" ? "Forward" : "Reply"}
      onKeyDown={(e) => {
        if (e.key === "Escape") {
          e.stopPropagation();
          closeComposer();
        }
        if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
          e.preventDefault();
          send();
        }
      }}
    >
      <label className="field">
        <span className="field-label">To</span>
        <input ref={toRef} value={to} onChange={(e) => setTo(e.target.value)} autoComplete="off" />
      </label>
      <label className="field">
        <span className="field-label">Subject</span>
        <input value={subject} onChange={(e) => setSubject(e.target.value)} autoComplete="off" />
      </label>
      <textarea
        ref={bodyRef}
        className="composer-body"
        aria-label="Message"
        rows={6}
        value={draft}
        onChange={(e) => setDraft(thread.id, e.target.value)}
      />
      {files.length > 0 && (
        <div className="composer-files">
          {files.map((f) => (
            <span className="chip file-chip" key={f}>
              <Icon name="paperclip" small />
              {f}
            </span>
          ))}
        </div>
      )}
      <div className="composer-actions">
        <button type="button" className="btn btn-main" onClick={send} title={`Send (${modKey} Enter)`}>
          <Icon name="send" />
          Send
        </button>
        <button type="button" className="btn" onClick={() => fileRef.current?.click()}>
          <Icon name="paperclip" />
          Attach
        </button>
        <input
          ref={fileRef}
          type="file"
          multiple
          hidden
          onChange={(e) => setFiles([...files, ...Array.from(e.target.files ?? []).map((f) => f.name)])}
        />
        <span className="composer-spacer" />
        {confirm ? (
          <button
            type="button"
            className="btn btn-danger"
            autoFocus
            onClick={() => discardDraft(thread.id)}
            onBlur={() => setConfirm(false)}
            onKeyDown={(e) => {
              if (e.key === "Escape") {
                e.stopPropagation();
                setConfirm(false);
              }
            }}
          >
            <Icon name="trash" />
            Discard draft
          </button>
        ) : (
          <button type="button" className="btn" onClick={() => setConfirm(true)}>
            <Icon name="trash" />
            Discard
          </button>
        )}
      </div>
    </div>
  );
}

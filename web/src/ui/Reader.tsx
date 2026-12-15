import { useEffect, useRef } from "react";
import { archive, back, markUnread, selectLayout, selectList, selectThread, selectView, toggleStar, trash, useApp } from "../app/store";
import { GlobalButtons } from "./GlobalButtons";
import { Icon, type IconName } from "./Icon";
import { ThreadView } from "./Thread";

function Action({ icon, label, keys, onClick, pressed }: { icon: IconName; label: string; keys: string; onClick: () => void; pressed?: boolean }) {
  return (
    <button
      type="button"
      className="btn btn-quiet bar-action"
      aria-label={label}
      title={`${label} (${keys})`}
      aria-pressed={pressed}
      onClick={onClick}
    >
      <Icon name={icon} />
      <span className="btn-label">{label}</span>
    </button>
  );
}

export function Reader({ hidden, dark }: { hidden: boolean; dark: boolean }) {
  const thread = useApp(selectThread);
  const layout = useApp(selectLayout);
  const view = useApp(selectView);
  const list = useApp(selectList);
  const focusReader = useApp((s) => s.focusReader);
  const scrollRef = useRef<HTMLDivElement>(null);
  const replace = layout.reader === "replace";

  const lastFocus = useRef(focusReader);
  useEffect(() => {
    if (lastFocus.current === focusReader) return;
    lastFocus.current = focusReader;
    if (!hidden) scrollRef.current?.focus({ preventScroll: true });
  }, [focusReader, hidden]);

  useEffect(() => {
    if (scrollRef.current) scrollRef.current.scrollTop = 0;
  }, [thread?.id]);

  return (
    <>
      <header className={`bar reader-bar labels-${view.variants.actionLabels}`}>
        <div className="bar-start">
          {replace && (
            <button type="button" className="btn btn-quiet bar-back" onClick={back} aria-label={`Back to ${list.title}`}>
              <Icon name="back" />
              <span className="back-label">{list.title}</span>
            </button>
          )}
          {thread && (
            <div className="bar-actions" role="toolbar" aria-label="Conversation actions">
              <Action icon="archive" label="Archive" keys="E" onClick={() => archive([thread.id])} />
              <Action icon="trash" label="Delete" keys="#" onClick={() => trash([thread.id])} />
              <Action
                icon={thread.starred ? "star-fill" : "star"}
                label={thread.starred ? "Unstar" : "Star"}
                keys="S"
                pressed={thread.starred}
                onClick={() => toggleStar(thread.id)}
              />
              <Action icon="mail" label={thread.unread ? "Mark read" : "Mark unread"} keys="⇧U" onClick={() => markUnread(thread.id)} />
            </div>
          )}
        </div>
        {replace && <GlobalButtons />}
      </header>
      <div className="reader-scroll" ref={scrollRef} tabIndex={-1}>
        {thread ? <ThreadView key={thread.id} thread={thread} dark={dark} /> : <p className="reader-empty">No conversation selected</p>}
      </div>
    </>
  );
}

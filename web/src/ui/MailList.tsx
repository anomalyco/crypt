import { useVirtualizer } from "@tanstack/react-virtual";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { scaledHeights, useRootPx } from "../app/metrics";
import { archiveStack, openItem, selectList, selectView, setCursor, toggleStar, useApp } from "../app/store";
import { scopeKey } from "../model/mailbox";
import { StackRow, ThreadRow } from "./Row";

// Whether the most recent input was a key press, so tabbing into the list
// places the cursor but a click or programmatic focus does not.
let keyboardModality = false;
if (typeof window !== "undefined") {
  window.addEventListener("keydown", (e) => {
    if (e.key === "Tab") keyboardModality = true;
  }, true);
  window.addEventListener("pointerdown", () => {
    keyboardModality = false;
  }, true);
}

export function MailList({ hidden }: { hidden: boolean }) {
  const view = useApp(selectView);
  const list = useApp(selectList);
  const cursor = useApp((s) => s.cursor);
  const focusList = useApp((s) => s.focusList);
  const drafts = useApp((s) => s.drafts);
  const index = useApp((s) => s.index);
  const route = useApp((s) => s.route);
  const now = useApp((s) => s.now);
  const narrow = useApp((s) => s.narrow);
  const px = useRootPx();
  const scrollRef = useRef<HTMLDivElement>(null);
  const sizerRef = useRef<HTMLDivElement>(null);
  const [focused, setFocused] = useState(false);

  const items = list.items;
  const heights = scaledHeights(view.row.density, px);
  // One-line rows need a wide list; on a phone they use the two-line template.
  const template = narrow && view.row.template === 1 ? 2 : view.row.template;
  const rowH = heights[template - 1]!;
  const headerH = heights[0];
  const scope = view.scope === "inbox" ? ({ kind: "inboxes" } as const) : route.scope;
  const unified = scope.kind !== "mailbox";
  const mine = useMemo(() => new Set(index.data.accounts.map((a) => a.address)), [index]);
  const context = `${view.id}|${route.stack}|${route.all}|${list.activeTab}|${scopeKey(scope)}`;

  const virtualizer = useVirtualizer({
    count: items.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: (i) => (items[i]?.type === "header" ? headerH : rowH),
    getItemKey: (i) => items[i]?.key ?? i,
    overscan: 10,
  });

  // Keep the reader's place by row index when the row height changes.
  const topIndex = useRef(0);
  topIndex.current = virtualizer.range?.startIndex ?? topIndex.current;
  const lastHeights = useRef(`${rowH}/${headerH}`);
  useLayoutEffect(() => {
    virtualizer.measure();
    const key = `${rowH}/${headerH}`;
    if (lastHeights.current !== key) {
      lastHeights.current = key;
      virtualizer.scrollToIndex(topIndex.current, { align: "start" });
    }
  }, [rowH, headerH, items, virtualizer]);

  // Rows below a removed or restored row slide into place.
  const lastContext = useRef(context);
  const lastKeys = useRef(items.map((i) => i.key).join("|"));
  useLayoutEffect(() => {
    const keys = items.map((i) => i.key).join("|");
    const sameContext = lastContext.current === context;
    if (sameContext && keys !== lastKeys.current && sizerRef.current) {
      const el = sizerRef.current;
      el.classList.add("is-collapsing");
      const t = window.setTimeout(() => el.classList.remove("is-collapsing"), 220);
      lastKeys.current = keys;
      return () => window.clearTimeout(t);
    }
    lastKeys.current = keys;
    lastContext.current = context;
  }, [items, context]);

  useLayoutEffect(() => {
    if (scrollRef.current) scrollRef.current.scrollTop = 0;
  }, [context]);

  useLayoutEffect(() => {
    const i = items.findIndex((it) => it.key === cursor);
    const el = scrollRef.current;
    if (i < 0 || !el) return;
    // Fixed heights make the offset exact; measure against the real scroll
    // position, since the virtualiser's copy can lag a frame.
    let start = 0;
    for (let k = 0; k < i; k++) start += items[k]!.type === "header" ? headerH : rowH;
    const size = items[i]?.type === "header" ? headerH : rowH;
    if (start < el.scrollTop) el.scrollTop = start;
    else if (start + size > el.scrollTop + el.clientHeight) el.scrollTop = start + size - el.clientHeight;
  }, [cursor, items, headerH, rowH]);

  useEffect(() => {
    if (!hidden) scrollRef.current?.focus({ preventScroll: true });
  }, [focusList, hidden]);

  const activeId = (() => {
    const item = items.find((i) => i.key === cursor);
    if (!item || item.type === "header") return undefined;
    return item.type === "stack" ? `row-stack-${item.section.id}` : `row-${item.thread.id}`;
  })();

  const onClick = (e: React.MouseEvent) => {
    const target = e.target as HTMLElement;
    const row = target.closest<HTMLElement>(".vrow");
    const key = row?.dataset.key;
    if (!key) return;
    const action = target.closest<HTMLElement>("[data-action]")?.dataset.action;
    if (action === "star") return toggleStar(key);
    if (action === "archive-stack") return archiveStack(key.slice("stack:".length));
    openItem(key);
  };

  const onFocus = (e: React.FocusEvent<HTMLDivElement>) => {
    setFocused(true);
    if (!cursor && keyboardModality && e.target === e.currentTarget) {
      const first = items.find((i) => i.type !== "header");
      if (first) setCursor(first.key);
    }
  };

  const virtualItems = virtualizer.getVirtualItems();

  return (
    <div
      ref={scrollRef}
      className={`list-scroll${focused ? " is-focused" : ""}`}
      role="listbox"
      aria-label={list.title}
      aria-activedescendant={activeId}
      tabIndex={0}
      onClick={onClick}
      onFocus={onFocus}
      onBlur={() => setFocused(false)}
    >
      {items.length === 0 && <p className="list-empty">No conversations</p>}
      <div ref={sizerRef} className="list-sizer" style={{ height: virtualizer.getTotalSize() }}>
        {virtualItems.map((v) => {
          const item = items[v.index]!;
          const style = { height: v.size, transform: `translateY(${v.start}px)` };
          if (item.type === "header") {
            return (
              <div key={v.key} className="vrow list-section" role="presentation" style={style}>
                {item.label}
              </div>
            );
          }
          return (
            <div key={v.key} className="vrow" data-key={item.key} role="presentation" style={style}>
              {item.type === "stack" ? (
                <StackRow
                  section={item.section}
                  threads={item.threads}
                  unread={item.unread}
                  template={template}
                  selected={cursor === item.key}
                />
              ) : (
                <ThreadRow
                  thread={item.thread}
                  template={template}
                  density={view.row.density}
                  selected={cursor === item.key}
                  account={unified ? (index.accountById.get(item.thread.accountId) ?? null) : null}
                  chips={index.chips(item.thread, scope)}
                  draft={item.thread.id in drafts}
                  mine={mine}
                  now={now}
                />
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
}

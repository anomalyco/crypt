import { useRef } from "react";
import {
  archiveStack,
  back,
  selectList,
  selectView,
  setAll,
  setChange,
  setNavPage,
  setTab,
  useApp,
} from "../app/store";
import { GlobalButtons } from "./GlobalButtons";
import { Icon } from "./Icon";
import { MailList } from "./MailList";
import { Stable } from "./Stable";

export function ListPane({ hidden }: { hidden: boolean }) {
  const view = useApp(selectView);
  const list = useApp(selectList);
  const route = useApp((s) => s.route);
  const narrow = useApp((s) => s.narrow);
  const tabsRef = useRef<HTMLDivElement>(null);

  const onTabKey = (e: React.KeyboardEvent) => {
    if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") return;
    e.preventDefault();
    e.stopPropagation();
    const i = list.tabs.findIndex((t) => t.id === list.activeTab);
    const next = list.tabs[(i + (e.key === "ArrowRight" ? 1 : -1) + list.tabs.length) % list.tabs.length];
    if (next) {
      setTab(next.id);
      tabsRef.current?.querySelector<HTMLElement>(`#tab-${next.id}`)?.focus();
    }
  };

  let left: React.ReactNode;
  if (route.stack) {
    left = (
      <>
        <button type="button" className="btn btn-quiet bar-back" onClick={back}>
          <Icon name="back" />
          <span className="btn-label">Inbox</span>
        </button>
        <h1 className="list-title">{list.title}</h1>
        <button type="button" className="btn" onClick={() => archiveStack(route.stack!)}>
          <Icon name="archive" />
          <span className="btn-label">Archive all</span>
        </button>
      </>
    );
  } else if (view.presentation === "tabs") {
    left = (
      <div className="segmented tabs" role="tablist" aria-label="Splits" ref={tabsRef} onKeyDown={onTabKey}>
        {list.tabs.map((t) => {
          const selected = t.id === list.activeTab;
          return (
            <button
              key={t.id}
              id={`tab-${t.id}`}
              type="button"
              role="tab"
              aria-selected={selected}
              aria-controls="list-panel"
              tabIndex={selected ? 0 : -1}
              className={`segment${selected ? " is-selected" : ""}`}
              onClick={() => setTab(t.id)}
            >
              <Stable text={t.name} />
              {t.unread > 0 && <span className="segment-count">{t.unread}</span>}
            </button>
          );
        })}
      </div>
    );
  } else if (view.allView) {
    left = (
      <div className="segmented" role="group" aria-label="View">
        <button type="button" className={`segment${route.all ? "" : " is-selected"}`} aria-pressed={!route.all} onClick={() => setAll(false)}>
          <Stable text="Inbox" />
        </button>
        <button type="button" className={`segment${route.all ? " is-selected" : ""}`} aria-pressed={route.all} onClick={() => setAll(true)}>
          <Stable text="All" />
        </button>
      </div>
    );
  } else {
    const canToggle = view.constraints.navigator === "optional" && !narrow;
    const narrowNav = narrow && view.panes.navigator;
    left = (
      <>
        {canToggle && (
          <button
            type="button"
            className={`btn btn-quiet btn-icon${view.panes.navigator ? " is-pressed" : ""}`}
            aria-pressed={view.panes.navigator}
            aria-label="Mailboxes"
            title="Mailboxes"
            onClick={() => setChange("navigator", !view.panes.navigator)}
          >
            <Icon name="sidebar" />
          </button>
        )}
        {narrowNav && (
          <button type="button" className="btn btn-quiet bar-back" onClick={() => setNavPage(true)}>
            <Icon name="back" />
            <span className="btn-label">Mailboxes</span>
          </button>
        )}
        <h1 className="list-title">{list.title}</h1>
      </>
    );
  }

  return (
    <>
      <header className="bar list-bar">
        <div className="bar-start">{left}</div>
        <GlobalButtons />
      </header>
      <div className="list-panel" id="list-panel" role={view.presentation === "tabs" ? "tabpanel" : undefined} aria-labelledby={view.presentation === "tabs" && list.activeTab ? `tab-${list.activeTab}` : undefined}>
        <MailList hidden={hidden} />
      </div>
    </>
  );
}

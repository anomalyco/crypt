import { useEffect, useLayoutEffect, useRef } from "react";
import { CommandMenu } from "../ui/CommandMenu";
import { IconSprite } from "../ui/Icon";
import { ListPane } from "../ui/ListPane";
import { Navigator } from "../ui/Navigator";
import { Reader } from "../ui/Reader";
import { SettingsPanel } from "../ui/Settings";
import { Toast } from "../ui/Toast";
import { installKeyboard } from "./keyboard";
import { scaledHeights, useRootPx, watchRootSize } from "./metrics";
import { selectLayout, selectView, useApp } from "./store";
import { useSystem } from "./system";

const cx = (...names: Array<string | false | null | undefined>) => names.filter(Boolean).join(" ");
const densities = ["compact", "default", "roomy"] as const;

export function App() {
  const appearance = useApp((s) => s.prefs.appearance);
  const view = useApp(selectView);
  const layout = useApp(selectLayout);
  const narrow = useApp((s) => s.narrow);
  const route = useApp((s) => s.route);
  const system = useSystem();
  const px = useRootPx();
  const probeRef = useRef<HTMLDivElement>(null);
  const dark = appearance === "dark" || (appearance === "system" && system.dark);
  const density = view.row.density;

  // Tokens switch by root class; row heights are written once as px.
  useLayoutEffect(() => {
    const root = document.documentElement;
    root.classList.toggle("theme-dark", dark);
    root.classList.toggle("theme-light", !dark);
    root.classList.toggle("contrast-more", system.contrast);
    for (const d of densities) root.classList.toggle(`density-${d}`, d === density);
    const [a, b, c] = scaledHeights(density, px);
    root.style.setProperty("--row-1", `${a}px`);
    root.style.setProperty("--row-2", `${b}px`);
    root.style.setProperty("--row-3", `${c}px`);
  }, [dark, system.contrast, density, px]);

  useEffect(() => (probeRef.current ? watchRootSize(probeRef.current) : undefined), []);
  useEffect(() => installKeyboard(), []);

  const open = route.thread !== null;
  const page = narrow ? (open ? "reader" : route.navPage && view.panes.navigator ? "nav" : "list") : null;
  const navVisible = narrow ? page === "nav" : layout.navigator;
  const listVisible = narrow ? page === "list" : !(layout.reader === "replace" && open);
  const readerVisible = narrow ? page === "reader" : layout.reader !== "replace" || open;

  return (
    <div className={cx("shell", `preset-${view.id}`, narrow ? "is-narrow" : `reader-${layout.reader}`, !narrow && layout.navigator && "nav-on")}>
      <aside className={cx("pane pane-nav", !navVisible && "pane-hidden")} inert={!navVisible}>
        <Navigator />
      </aside>
      <section className={cx("pane pane-list", !listVisible && "pane-hidden")} inert={!listVisible} aria-label="Messages">
        <ListPane hidden={!listVisible} />
      </section>
      <section className={cx("pane pane-reader", !readerVisible && "pane-hidden")} inert={!readerVisible} aria-label="Conversation">
        <Reader hidden={!readerVisible} dark={dark} />
      </section>
      <CommandMenu />
      <SettingsPanel />
      <Toast />
      <div className="rem-probe" ref={probeRef} />
      <IconSprite />
    </div>
  );
}

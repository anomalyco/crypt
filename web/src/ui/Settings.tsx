import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { isPresetDefault, resetPreset, selectView, setAppearance, setChange, setOverlay, setPreset, useApp } from "../app/store";
import { presetOrder, presets, readerLabel, type Density, type ViewSpec } from "../model/views";
import { Icon } from "./Icon";
import { Stable } from "./Stable";

/** A small drawing of the panes a preset shows, drawn from its view spec. */
function PaneGlyph({ spec }: { spec: ViewSpec }) {
  const nav = spec.panes.navigator;
  const reader = spec.panes.reader;
  const x0 = nav ? 9 : 2;
  return (
    <svg className="pane-glyph" viewBox="0 0 40 28" aria-hidden="true">
      <rect x="0.75" y="0.75" width="38.5" height="26.5" rx="4" className="glyph-frame" />
      {nav && <rect x="2.5" y="2.5" width="5" height="23" rx="1.5" className="glyph-nav" />}
      {reader === "right" && (
        <>
          <rect x={x0 + 0.5} y="2.5" width={(37.5 - x0) * 0.42} height="23" rx="1.5" className="glyph-list" />
          <rect x={x0 + 1.5 + (37.5 - x0) * 0.42} y="2.5" width={(37.5 - x0) * 0.58 - 1.5} height="23" rx="1.5" className="glyph-reader" />
        </>
      )}
      {reader === "bottom" && (
        <>
          <rect x={x0 + 0.5} y="2.5" width={37 - x0} height="9" rx="1.5" className="glyph-list" />
          <rect x={x0 + 0.5} y="13" width={37 - x0} height="12.5" rx="1.5" className="glyph-reader" />
        </>
      )}
      {reader === "replace" && (
        <rect x={spec.id === "calm" ? 11 : x0 + 0.5} y="2.5" width={spec.id === "calm" ? 18 : 37 - x0} height="23" rx="1.5" className="glyph-list" />
      )}
      {spec.presentation === "tabs" && (
        <>
          <rect x="4" y="4.5" width="6" height="2.5" rx="1" className="glyph-mark" />
          <rect x="12" y="4.5" width="5" height="2.5" rx="1" className="glyph-dim" />
          <rect x="19" y="4.5" width="5" height="2.5" rx="1" className="glyph-dim" />
        </>
      )}
    </svg>
  );
}

function Choice<T extends string>({
  label,
  value,
  options,
  onChange,
}: {
  label: string;
  value: T;
  options: Array<{ value: T; label: string }>;
  onChange: (v: T) => void;
}) {
  return (
    <div className="setting">
      <span className="setting-label" id={`setting-${label}`}>
        {label}
      </span>
      <div className="segmented setting-options" role="radiogroup" aria-labelledby={`setting-${label}`}>
        {options.map((o) => (
          <button
            key={o.value}
            type="button"
            role="radio"
            aria-checked={value === o.value}
            className={`segment${value === o.value ? " is-selected" : ""}`}
            onClick={() => onChange(o.value)}
          >
            <Stable text={o.label} />
          </button>
        ))}
      </div>
    </div>
  );
}

export function SettingsPanel() {
  const open = useApp((s) => s.overlay === "settings");
  const narrow = useApp((s) => s.narrow);
  const ref = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState<{ top: number; left: number } | null>(null);
  const returnFocus = useRef<HTMLElement | null>(null);

  useLayoutEffect(() => {
    if (!open) return;
    returnFocus.current = document.activeElement as HTMLElement | null;
    const width = 360;
    const anchor = document.querySelector<HTMLElement>(".pane:not(.pane-hidden) .settings-trigger");
    const rect = anchor?.getBoundingClientRect();
    if (rect && rect.width > 0) {
      setPos({ top: rect.bottom + 6, left: Math.max(8, Math.min(window.innerWidth - width - 8, rect.right - width)) });
    } else {
      setPos({ top: 56, left: window.innerWidth - width - 12 });
    }
  }, [open]);

  useEffect(() => {
    if (!open) return;
    ref.current?.querySelector<HTMLElement>(".segment.is-selected, button")?.focus({ preventScroll: true });
    const onDown = (e: PointerEvent) => {
      const t = e.target as HTMLElement;
      if (!ref.current?.contains(t) && !t.closest(".settings-trigger")) setOverlay("none");
    };
    window.addEventListener("pointerdown", onDown);
    return () => {
      window.removeEventListener("pointerdown", onDown);
      const back = returnFocus.current;
      if (back?.isConnected && !back.closest(".pane-hidden")) back.focus({ preventScroll: true });
    };
  }, [open]);

  if (!open) return null;
  return (
    <div
      ref={ref}
      className={`settings${narrow ? " is-sheet" : ""}`}
      role="dialog"
      aria-label="Settings"
      style={narrow || !pos ? undefined : { top: pos.top, left: pos.left }}
    >
      <SettingsBody />
    </div>
  );
}

function SettingsBody() {
  const view = useApp(selectView);
  const appearance = useApp((s) => s.prefs.appearance);
  const untouched = useApp(isPresetDefault);
  const densities: Density[] = ["compact", "default", "roomy"];

  return (
    <>
      <div className="settings-head">
        <h2 className="settings-title">Settings</h2>
        <button type="button" className="btn btn-quiet btn-icon" aria-label="Close settings" onClick={() => setOverlay("none")}>
          <Icon name="close" />
        </button>
      </div>
      <div className="setting">
        <span className="setting-label" id="setting-layout">
          Layout
        </span>
        <div className="preset-grid" role="radiogroup" aria-labelledby="setting-layout">
          {presetOrder.map((id) => {
            const spec = presets[id];
            const selected = view.id === id;
            return (
              <button
                key={id}
                type="button"
                role="radio"
                aria-checked={selected}
                className={`preset-option${selected ? " is-selected" : ""}`}
                onClick={() => setPreset(id)}
              >
                <PaneGlyph spec={id === view.id ? view : spec} />
                <Stable text={spec.name} />
              </button>
            );
          })}
        </div>
      </div>
      {view.constraints.readers.length > 1 && (
        <Choice
          label="Reading pane"
          value={view.panes.reader}
          options={view.constraints.readers.map((r) => ({ value: r, label: readerLabel(r) }))}
          onChange={(r) => setChange("reader", r)}
        />
      )}
      {view.constraints.navigator === "optional" && (
        <Choice
          label="Mailboxes"
          value={view.panes.navigator ? "shown" : "hidden"}
          options={[
            { value: "shown", label: "Shown" },
            { value: "hidden", label: "Hidden" },
          ]}
          onChange={(v) => setChange("navigator", v === "shown")}
        />
      )}
      <Choice
        label="Density"
        value={view.row.density}
        options={densities.map((d) => ({ value: d, label: d[0]!.toUpperCase() + d.slice(1) }))}
        onChange={(d) => setChange("density", d)}
      />
      <Choice
        label="Appearance"
        value={appearance}
        options={[
          { value: "system", label: "System" },
          { value: "light", label: "Light" },
          { value: "dark", label: "Dark" },
        ]}
        onChange={setAppearance}
      />
      <div className="settings-foot">
        <button type="button" className="btn" disabled={untouched} onClick={resetPreset}>
          Reset to {view.name}
        </button>
      </div>
    </>
  );
}

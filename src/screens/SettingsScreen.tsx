import { AnimatePresence, LayoutGroup, motion } from "motion/react";
import {
  type DragEvent,
  type FormEvent,
  type ReactNode,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { Card } from "../components/Card";
import { Segmented, Toggle } from "../components/Controls";
import form from "../components/Form.module.css";
import { StatusPill } from "../components/StatusPill";
import { WidgetOptionsForm } from "../components/WidgetOptionsForm";
import { api } from "../lib/api";
import { useLive } from "../lib/liveUsage";
import { showWidget, updateSettings, useSettings, useWidgetConfig } from "../lib/settings";
import type { AppSettings, PauseKind, SettingsPatch, Theme } from "../types/api";
import styles from "./Screen.module.css";
import own from "./SettingsScreen.module.css";
import {
  type CardId,
  DEFAULT_LAYOUT,
  type Layout,
  forgetLayout,
  loadLayout,
  moveCard,
  saveLayout,
  sameLayout,
  singleColumn,
  stepCard,
} from "./settingsLayout";

const IDLE_MINUTES = [1, 2, 3, 5, 10, 15, 20, 30, 45, 60];
/** Day reset choices: midnight to 6 AM, every half hour. */
const RESET_TIMES = Array.from({ length: 13 }, (_, i) => {
  const minutes = i * 30;
  return `${String(Math.floor(minutes / 60)).padStart(2, "0")}:${minutes % 60 ? "30" : "00"}`;
});
const THEMES: { value: Theme; label: string }[] = [
  { value: "system", label: "Match Windows" },
  { value: "light", label: "Light" },
  { value: "dark", label: "Dark" },
];

export function SettingsScreen() {
  const settings = useSettings();
  const [error, setError] = useState<string | null>(null);
  const [layout, setLayout] = useState(loadLayout);

  const save = (patch: SettingsPatch) => {
    setError(null);
    updateSettings(patch).catch((e: unknown) => setError(String(e)));
  };
  const changeLayout = (next: Layout) => {
    setLayout(next);
    saveLayout(next);
  };

  return (
    <div className={styles.stack}>
      <header className={styles.header}>
        <div>
          <h1 className={styles.title}>Settings</h1>
          <p className={styles.subtitle}>
            Saved on this PC as you change them. Drag a card by its ⠿ handle to move it.
          </p>
        </div>
        {!sameLayout(layout, DEFAULT_LAYOUT) && (
          <button className={form.secondary} onClick={() => changeLayout(DEFAULT_LAYOUT)}>
            Reset layout
          </button>
        )}
      </header>

      {error && <p className={`${form.status} ${form.error}`}>{error}</p>}

      {settings === null ? (
        <p className={styles.muted}>Loading…</p>
      ) : (
        <CardBoard
          layout={layout}
          onChange={changeLayout}
          render={(id, handle) => {
            switch (id) {
              case "tracking":
                return <TrackingCard settings={settings} save={save} handle={handle} />;
              case "widget":
                return <WidgetCard handle={handle} />;
              case "general":
                return <GeneralCard settings={settings} save={save} handle={handle} />;
              case "ignore":
                return <IgnoreCard settings={settings} save={save} handle={handle} />;
              case "data":
                return <DataCard settings={settings} handle={handle} />;
              case "about":
                return <AboutCard settings={settings} handle={handle} />;
            }
          }}
        />
      )}
    </div>
  );
}

const CARD_TITLES: Record<CardId, string> = {
  tracking: "Tracking",
  widget: "Widget",
  general: "General",
  ignore: "Don’t track",
  data: "Your data",
  about: "About",
};

/** Two columns need this much room; below it the cards stack in one. */
const TWO_COLUMNS_MIN = 784;

/**
 * The cards in two columns. Drag a card by its handle to another place, in
 * either column; the arrow keys move it too while the handle has focus.
 * Narrow windows show one column, without handles.
 */
function CardBoard({
  layout,
  onChange,
  render,
}: {
  layout: Layout;
  onChange: (layout: Layout) => void;
  render: (id: CardId, handle: ReactNode) => ReactNode;
}) {
  const board = useRef<HTMLDivElement>(null);
  const [wide, setWide] = useState(true);
  const [dragging, setDragging] = useState<CardId | null>(null);
  // Where the card would land: its column, and the index among that
  // column's other cards.
  const [target, setTarget] = useState<{ column: 0 | 1; index: number } | null>(null);

  useEffect(() => {
    const element = board.current;
    if (!element) return;
    const observer = new ResizeObserver(([entry]) =>
      setWide(entry.contentRect.width >= TWO_COLUMNS_MIN),
    );
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  const endDrag = () => {
    setDragging(null);
    setTarget(null);
  };

  const dragOver = (e: DragEvent<HTMLDivElement>, column: 0 | 1) => {
    if (!dragging) return;
    e.preventDefault();
    e.dataTransfer.dropEffect = "move";
    const others = [...e.currentTarget.querySelectorAll<HTMLElement>("[data-card]")].filter(
      (el) => el.dataset.card !== dragging,
    );
    let index = others.findIndex((el) => {
      const box = el.getBoundingClientRect();
      return e.clientY < box.top + box.height / 2;
    });
    if (index === -1) index = others.length;
    if (target?.column !== column || target.index !== index) setTarget({ column, index });
  };

  const drop = (e: DragEvent<HTMLDivElement>) => {
    e.preventDefault();
    if (dragging && target) onChange(moveCard(layout, dragging, target.column, target.index));
    endDrag();
  };

  // The line showing where the dragged card would go: above a card, below
  // the last one, or in an empty column.
  const mark = (id: CardId): "before" | "after" | undefined => {
    if (!dragging || !target) return undefined;
    const others = layout[target.column].filter((card) => card !== dragging);
    if (others[target.index] === id) return "before";
    if (target.index === others.length && others[others.length - 1] === id) return "after";
    return undefined;
  };

  const handle = (id: CardId) => (
    <button
      className={own.handle}
      draggable
      data-handle={id}
      aria-label={`Move the ${CARD_TITLES[id]} card (arrow keys)`}
      title="Drag to move this card"
      onDragStart={(e) => {
        const card = e.currentTarget.closest<HTMLElement>("[data-card]");
        e.dataTransfer.effectAllowed = "move";
        e.dataTransfer.setData("text/plain", id);
        if (card) {
          const box = card.getBoundingClientRect();
          e.dataTransfer.setDragImage(card, e.clientX - box.left, e.clientY - box.top);
        }
        // After the browser has taken its picture of the card.
        setTimeout(() => setDragging(id), 0);
      }}
      onDragEnd={endDrag}
      onKeyDown={(e) => {
        const direction = KEY_DIRECTIONS[e.key];
        if (!direction) return;
        e.preventDefault();
        onChange(stepCard(layout, id, direction));
        // The card may have moved to the other column: keep the focus on it.
        requestAnimationFrame(() =>
          board.current?.querySelector<HTMLElement>(`[data-handle="${id}"]`)?.focus(),
        );
      }}
    >
      <svg viewBox="0 0 10 16" width="10" height="16" aria-hidden>
        {[3, 8, 13].flatMap((y) => [
          <circle key={`a${y}`} cx="2.5" cy={y} r="1.5" />,
          <circle key={`b${y}`} cx="7.5" cy={y} r="1.5" />,
        ])}
      </svg>
    </button>
  );

  const slot = (id: CardId, withHandle: boolean) => (
    <motion.div
      key={id}
      layoutId={`settings-card-${id}`}
      layout="position"
      className={own.slot}
      data-card={id}
      data-dragged={dragging === id || undefined}
      data-mark={mark(id)}
    >
      {render(id, withHandle ? handle(id) : null)}
    </motion.div>
  );

  return (
    <div ref={board} className={own.board} data-wide={wide}>
      <LayoutGroup id="settings-cards">
        {wide ? (
          ([0, 1] as const).map((column) => (
            <div
              key={column}
              className={own.column}
              data-empty-target={
                (target?.column === column && layout[column].every((card) => card === dragging)) ||
                undefined
              }
              onDragOver={(e) => dragOver(e, column)}
              onDrop={drop}
            >
              {layout[column].map((id) => slot(id, true))}
            </div>
          ))
        ) : (
          <div className={own.column}>{singleColumn(layout).map((id) => slot(id, false))}</div>
        )}
      </LayoutGroup>
    </div>
  );
}

const KEY_DIRECTIONS: Record<string, "up" | "down" | "left" | "right" | undefined> = {
  ArrowUp: "up",
  ArrowDown: "down",
  ArrowLeft: "left",
  ArrowRight: "right",
};

interface CardProps {
  settings: AppSettings;
  save: (patch: SettingsPatch) => void;
  handle: ReactNode;
}

function WidgetCard({ handle }: { handle: ReactNode }) {
  const widget = useWidgetConfig();
  return (
    <Card title="Widget" handle={handle}>
      {widget === null ? (
        <p className={styles.muted}>Loading…</p>
      ) : (
        <div className={form.form}>
          <Toggle
            title="Show the widget"
            hint="Also in the tray menu. Hover the widget for its toolbar and ⚙ settings."
            checked={widget.visible}
            onChange={showWidget}
          />
          <WidgetOptionsForm config={widget} />
        </div>
      )}
    </Card>
  );
}

function TrackingCard({ settings, save, handle }: CardProps) {
  const status = useLive((s) => s.status);
  const paused = status?.pausedUntil != null;
  const pause = (kind: PauseKind) =>
    api.pauseTracking(kind).catch((e: unknown) => console.error("pause failed", e));

  return (
    <Card title="Tracking" aside={status && <StatusPill status={status} />} handle={handle}>
      <div className={form.form}>
        <div className={form.field}>
          <span>{paused ? "Tracking is paused" : "Pause tracking"}</span>
          <div className={form.buttons}>
            {paused ? (
              <button className={form.primary} onClick={() => void pause("resume")}>
                Resume tracking
              </button>
            ) : (
              <>
                <button className={form.secondary} onClick={() => void pause("15m")}>
                  15 minutes
                </button>
                <button className={form.secondary} onClick={() => void pause("1h")}>
                  1 hour
                </button>
                <button className={form.secondary} onClick={() => void pause("tomorrow")}>
                  Until tomorrow
                </button>
              </>
            )}
          </div>
        </div>

        <div className={form.pair}>
          <label className={form.field}>
            <span>Idle after</span>
            <select
              value={settings.idleTimeoutSec}
              onChange={(e) => save({ idleTimeoutSec: Number(e.target.value) })}
            >
              {IDLE_MINUTES.map((m) => (
                <option key={m} value={m * 60}>
                  {m} {m === 1 ? "minute" : "minutes"} without input
                </option>
              ))}
              {!IDLE_MINUTES.includes(settings.idleTimeoutSec / 60) && (
                <option value={settings.idleTimeoutSec}>{settings.idleTimeoutSec} seconds</option>
              )}
            </select>
          </label>
          <label className={form.field}>
            <span>New day starts at</span>
            <select value={settings.dayReset} onChange={(e) => save({ dayReset: e.target.value })}>
              {RESET_TIMES.map((time) => (
                <option key={time} value={time}>
                  {time === "00:00" ? "Midnight" : time}
                </option>
              ))}
              {!RESET_TIMES.includes(settings.dayReset) && (
                <option value={settings.dayReset}>{settings.dayReset}</option>
              )}
            </select>
          </label>
        </div>
        <small className={form.note}>
          Idle time is kept separately and never counts as screen time. Fullscreen games and videos
          never go idle. A later day start keeps late nights on the day they began.
        </small>

        <AnimatePresence initial={false}>
          {settings.restartNeeded && (
            <motion.div
              className={own.banner}
              initial={{ opacity: 0, height: 0 }}
              animate={{ opacity: 1, height: "auto" }}
              exit={{ opacity: 0, height: 0 }}
            >
              <span>The new day start applies after ScreenGlance restarts.</span>
              <button className={form.primary} onClick={() => void api.restartApp()}>
                Restart now
              </button>
            </motion.div>
          )}
        </AnimatePresence>
      </div>
    </Card>
  );
}

function GeneralCard({ settings, save, handle }: CardProps) {
  return (
    <Card title="General" handle={handle}>
      <div className={form.form}>
        <Toggle
          title="Start with Windows"
          hint="Starts in the tray when you sign in, so no time goes untracked."
          checked={settings.startWithWindows}
          onChange={(startWithWindows) => save({ startWithWindows })}
        />
        <div className={form.field}>
          <span>Theme</span>
          <Segmented
            label="Theme"
            value={settings.theme}
            options={THEMES}
            onChange={(theme) => save({ theme })}
          />
        </div>
      </div>
    </Card>
  );
}

/** Apps never tracked, on top of Windows' own shell parts (Start, search, ...). */
function IgnoreCard({ settings, save, handle }: CardProps) {
  const apps = useLive((s) => s.apps);
  const [typed, setTyped] = useState("");
  const ignored = useMemo(
    () => new Set(settings.ignoreExes.map((exe) => exe.toLowerCase())),
    [settings.ignoreExes],
  );
  const choices = useMemo(
    () =>
      [...apps.values()]
        .filter((app) => app.exeName && !ignored.has(app.exeName.toLowerCase()))
        .sort((a, b) => a.name.localeCompare(b.name)),
    [apps, ignored],
  );
  const nameOf = (exe: string) =>
    [...apps.values()].find((app) => app.exeName.toLowerCase() === exe.toLowerCase())?.name;

  const add = (exe: string) => {
    const name = exe.trim();
    if (!name || ignored.has(name.toLowerCase())) return;
    save({ ignoreExes: [...settings.ignoreExes, name] });
  };
  const addTyped = (e: FormEvent) => {
    e.preventDefault();
    add(typed);
    setTyped("");
  };

  return (
    <Card title="Don’t track" handle={handle}>
      <div className={form.form}>
        <small className={form.note}>
          Time in these apps isn’t recorded at all from now on. (To keep tracking an app but leave
          it out of your totals, hide it on its page under Apps instead.)
        </small>
        {settings.ignoreExes.length > 0 ? (
          <ul className={own.chips}>
            {settings.ignoreExes.map((exe) => (
              <li key={exe} className={own.chip}>
                <span>{nameOf(exe) ?? exe}</span>
                <button
                  aria-label={`Track ${exe} again`}
                  title="Track again"
                  onClick={() => save({ ignoreExes: settings.ignoreExes.filter((e) => e !== exe) })}
                >
                  ×
                </button>
              </li>
            ))}
          </ul>
        ) : (
          <p className={styles.muted}>Every app is tracked.</p>
        )}
        <div className={form.pair}>
          <label className={form.field}>
            <span>Add an app you’ve used</span>
            <select value="" onChange={(e) => add(e.target.value)}>
              <option value="" disabled>
                Pick an app
              </option>
              {choices.map((app) => (
                <option key={app.appId} value={app.exeName}>
                  {app.name} ({app.exeName})
                </option>
              ))}
            </select>
          </label>
          <form className={form.field} onSubmit={addTyped}>
            <span>Or type its program name</span>
            <input
              value={typed}
              placeholder="Game.exe"
              spellCheck={false}
              onChange={(e) => setTyped(e.target.value)}
            />
          </form>
        </div>
      </div>
    </Card>
  );
}

function DataCard({ settings, handle }: { settings: AppSettings; handle: ReactNode }) {
  const [exported, setExported] = useState<string | null>(null);
  const [exporting, setExporting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [typed, setTyped] = useState("");
  const [resetSettings, setResetSettings] = useState(false);

  const exportData = () => {
    setExporting(true);
    setError(null);
    api
      .exportData()
      .then(setExported)
      .catch((e: unknown) => setError(String(e)))
      .finally(() => setExporting(false));
  };

  return (
    <Card title="Your data" handle={handle}>
      <div className={form.form}>
        <small className={form.note}>
          Everything is stored only on this PC, in <code>{settings.dataDir}</code>. Nothing is ever
          sent anywhere.
        </small>
        <div className={form.buttons}>
          <button className={form.secondary} disabled={exporting} onClick={exportData}>
            {exporting ? "Exporting…" : "Export (JSON + CSV)"}
          </button>
          <button className={form.secondary} onClick={() => void api.openFolder("data")}>
            Open data folder
          </button>
        </div>
        {exported && (
          <small className={form.note}>
            Saved to <code>{exported}</code>
          </small>
        )}
        {error && <small className={`${form.status} ${form.error}`}>{error}</small>}

        {!confirming ? (
          <div>
            <button className={form.danger} onClick={() => setConfirming(true)}>
              Delete all data…
            </button>
          </div>
        ) : (
          <div className={own.danger}>
            <strong>Delete everything ScreenGlance has recorded?</strong>
            <span>
              Screen time, launches, apps, limits and messages are deleted for good, and
              ScreenGlance restarts. Export first if you might want them.
            </span>
            <Toggle
              title="Also reset settings"
              checked={resetSettings}
              onChange={setResetSettings}
            />
            <label className={form.field}>
              <span>Type DELETE to confirm</span>
              <input value={typed} onChange={(e) => setTyped(e.target.value)} />
            </label>
            <div className={form.buttons}>
              <button
                className={form.danger}
                disabled={typed !== "DELETE"}
                onClick={() => {
                  if (resetSettings) forgetLayout();
                  api.deleteAllData(resetSettings).catch((e: unknown) => setError(String(e)));
                }}
              >
                Delete everything
              </button>
              <button
                className={form.secondary}
                onClick={() => {
                  setConfirming(false);
                  setTyped("");
                }}
              >
                Cancel
              </button>
            </div>
          </div>
        )}
      </div>
    </Card>
  );
}

function AboutCard({ settings, handle }: { settings: AppSettings; handle: ReactNode }) {
  return (
    <Card title="About" handle={handle}>
      <div className={form.form}>
        <p className={own.about}>
          <strong>ScreenGlance {settings.version}</strong>
          <span>
            Beta: numbers are worth double-checking against your own sense of the day while it’s
            tested over time. Provided as is, without warranty (MIT License).
          </span>
        </p>
        <div className={form.buttons}>
          <button className={form.secondary} onClick={() => void api.openFolder("logs")}>
            Open log folder
          </button>
        </div>
      </div>
    </Card>
  );
}

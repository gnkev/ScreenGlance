import { getCurrentWindow } from "@tauri-apps/api/window";
import { AnimatePresence, motion, useReducedMotion } from "motion/react";
import { type MouseEvent, type ReactNode, useEffect, useRef, useState } from "react";
import { AnimatedValue } from "../components/AnimatedValue";
import { AppIcon } from "../components/AppIcon";
import { LimitBar } from "../components/LimitBar";
import { LimitIcon } from "../components/LimitIcon";
import { WidgetOptionsForm } from "../components/WidgetOptionsForm";
import { api } from "../lib/api";
import { formatDuration } from "../lib/format";
import {
  appliesOn,
  limitName,
  limitSec,
  reloadLimits,
  remainingText,
  selectUsed,
  startLimits,
  useAppLimit,
  useLimits,
} from "../lib/limits";
import { selectApp, selectUsage, startLiveUsage, useLive } from "../lib/liveUsage";
import { SIZE_LABELS, setWidgetOptions, showWidget, useWidgetConfig } from "../lib/settings";
import type { LimitInfo, WidgetConfig, WidgetSize } from "../types/api";
import { useDailyMessage, useFitWindow, useOled } from "./hooks";
import styles from "./Widget.module.css";

/**
 * The desktop widget (SPEC §10): greeting and daily message, today's total
 * (click it for the dashboard), top apps with live limit bars, and on the
 * large size the category and whole-PC limits. Drag it anywhere; hover it
 * for the toolbar, whose ⚙ opens the widget's settings in the card.
 */
export function Widget() {
  useEffect(() => startLiveUsage(), []);
  useEffect(() => startLimits(), []);
  const day = useLive((s) => s.day);
  // Time added to limits is per day: re-read them when the day changes.
  useEffect(() => {
    if (day) void reloadLimits();
  }, [day]);

  const config = useWidgetConfig();
  const message = useDailyMessage();
  const [hovered, setHovered] = useState(false);
  const [panel, setPanel] = useState(false);
  const oled = useOled(config, hovered || panel);
  const reduceMotion = useReducedMotion();
  const card = useRef<HTMLDivElement>(null);
  const size = config?.size ?? "medium";
  useFitWindow(card, config ? panel || size !== "small" : null);

  // Drag from anywhere except buttons and the settings panel.
  const drag = (e: MouseEvent) => {
    const target = e.target as HTMLElement;
    if (e.button !== 0 || target.closest("button, [data-no-drag]")) return;
    void getCurrentWindow().startDragging();
  };

  const showMessage = config?.showMessage ?? true;
  return (
    <div className={styles.stage}>
      <motion.div
        ref={card}
        className={styles.card}
        data-size={size}
        data-black={!!config?.oled && config.oledBlack}
        initial={{ opacity: 0, scale: 0.96 }}
        animate={{ opacity: oled.opacity, scale: 1, x: oled.x, y: oled.y }}
        transition={{
          opacity: { duration: oled.dim ? 1.5 : 0.25 },
          // The drift is slow so it's never noticed; instant with reduced motion.
          x: { duration: reduceMotion ? 0 : 2 },
          y: { duration: reduceMotion ? 0 : 2 },
        }}
        onMouseEnter={() => {
          setHovered(true);
          oled.wake();
        }}
        onMouseLeave={() => setHovered(false)}
        onMouseDown={drag}
      >
        <div className={styles.greeting}>
          {panel ? "Widget settings" : (message?.greeting ?? "Hello")}
        </div>
        <AnimatePresence>
          {(hovered || panel) && config && (
            <Toolbar config={config} panel={panel} togglePanel={() => setPanel((p) => !p)} />
          )}
        </AnimatePresence>
        {panel && config ? (
          <SettingsPanel config={config} onClose={() => setPanel(false)} />
        ) : (
          <>
            {size !== "small" && showMessage && message && (
              <p className={styles.message}>{message.text}</p>
            )}
            <Total />
            {size === "small" ? (
              showMessage && message && <p className={styles.message}>{message.text}</p>
            ) : (
              <TopApps count={config?.topApps ?? 3} />
            )}
            {size === "large" && <OtherLimits />}
          </>
        )}
      </motion.div>
    </div>
  );
}

/** The widget's options, inside the card. */
function SettingsPanel({ config, onClose }: { config: WidgetConfig; onClose: () => void }) {
  return (
    <div className={styles.panel} data-no-drag>
      <WidgetOptionsForm config={config} compact />
      <div className={styles.panelActions}>
        <button
          className={styles.link}
          onClick={() => {
            onClose();
            void api.openDashboard("settings");
          }}
        >
          All settings…
        </button>
        <button className={styles.done} onClick={onClose}>
          Done
        </button>
      </div>
    </div>
  );
}

function Total() {
  const total = useLive((s) => s.totals.activeSec);
  return (
    <button
      className={styles.total}
      title="Open the dashboard"
      onClick={() => void api.openDashboard()}
    >
      <AnimatedValue value={total} className={styles.totalValue} />
      <span className={styles.totalLabel}>today</span>
    </button>
  );
}

function TopApps({ count }: { count: number }) {
  const order = useLive((s) => s.order);
  const usage = useLive((s) => s.usage);
  const top = order.filter((id) => (usage.get(id)?.activeSec ?? 0) > 0).slice(0, count);
  if (top.length === 0) return <p className={styles.empty}>Nothing tracked yet today.</p>;
  return (
    <ul className={styles.list}>
      {top.map((id) => (
        <TopApp key={id} appId={id} />
      ))}
    </ul>
  );
}

function TopApp({ appId }: { appId: number }) {
  const app = useLive(selectApp(appId));
  const used = useLive(selectUsage(appId)).activeSec;
  const day = useLive((s) => s.day);
  const limit = useAppLimit(appId);
  return (
    <Row
      icon={app ? <AppIcon app={app} size={28} /> : <span className={styles.iconGap} />}
      name={app?.name ?? "…"}
      value={formatDuration(used)}
      bar={
        limit && appliesOn(limit, day) ? (
          <LimitBar usedSec={used} limitSec={limitSec(limit)} />
        ) : null
      }
    />
  );
}

/** Category and whole-PC limits that apply today (large size). */
function OtherLimits() {
  const limits = useLimits();
  const day = useLive((s) => s.day);
  const shown = (limits ?? []).filter((l) => l.scope !== "app" && appliesOn(l, day));
  return (
    <section className={styles.limits}>
      <h3 className={styles.sectionTitle}>Limits</h3>
      {shown.length === 0 ? (
        <p className={styles.empty}>No category or whole-PC limits today.</p>
      ) : (
        <ul className={styles.list}>
          {shown.map((limit) => (
            <LimitRow key={limit.id} limit={limit} />
          ))}
        </ul>
      )}
    </section>
  );
}

function LimitRow({ limit }: { limit: LimitInfo }) {
  const used = useLive(selectUsed(limit));
  const total = limitSec(limit);
  return (
    <Row
      icon={<LimitIcon limit={limit} size={28} />}
      name={limitName(limit)}
      value={remainingText(used, total)}
      bar={<LimitBar usedSec={used} limitSec={total} />}
    />
  );
}

function Row({
  icon,
  name,
  value,
  bar,
}: {
  icon: ReactNode;
  name: string;
  value: string;
  bar: ReactNode;
}) {
  return (
    <li className={styles.row}>
      {icon}
      <div className={styles.rowMain}>
        <div className={styles.rowLine}>
          <span className={styles.rowName}>{name}</span>
          <span className={styles.rowValue}>{value}</span>
        </div>
        {bar}
      </div>
    </li>
  );
}

const NEXT_SIZE: Record<WidgetSize, WidgetSize> = {
  small: "medium",
  medium: "large",
  large: "small",
};

function Toolbar({
  config,
  panel,
  togglePanel,
}: {
  config: WidgetConfig;
  panel: boolean;
  togglePanel: () => void;
}) {
  const pinned = config.mode === "desktop";
  const next = NEXT_SIZE[config.size];
  return (
    <motion.div
      className={styles.toolbar}
      initial={{ opacity: 0, y: -4 }}
      animate={{ opacity: 1, y: 0 }}
      exit={{ opacity: 0, y: -4 }}
      transition={{ duration: 0.15 }}
    >
      <ToolButton
        label={`Size: ${SIZE_LABELS[config.size]}. Click for ${SIZE_LABELS[next]}`}
        onClick={() => setWidgetOptions({ size: next })}
      >
        <span className={styles.sizeLetter}>{config.size.charAt(0).toUpperCase()}</span>
      </ToolButton>
      {/* A toggle: highlighted while kept on top. Off, the widget sits on the
          desktop and goes behind your windows when you click one of them. */}
      <ToolButton
        label={
          pinned
            ? "Keep on top: off (stays behind your windows). Click to keep on top"
            : "Keep on top: on. Click to let it sit behind your windows"
        }
        active={!pinned}
        onClick={() => setWidgetOptions({ mode: pinned ? "top" : "desktop" })}
      >
        <Icon d="M12 17v5M8 3h8l-1.5 6L18 12.5H6L9.5 9 8 3Z" />
      </ToolButton>
      <ToolButton
        label={panel ? "Close widget settings" : "Widget settings (OLED care and more)"}
        active={panel}
        onClick={togglePanel}
      >
        <Icon d="M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6ZM19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1Z" />
      </ToolButton>
      <ToolButton label="Open the dashboard" onClick={() => void api.openDashboard()}>
        <Icon d="M14 4h6v6M20 4l-8 8M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5" />
      </ToolButton>
      <ToolButton
        label="Hide the widget (show it again from the tray or Settings)"
        onClick={() => showWidget(false)}
      >
        <Icon d="M6 6l12 12M18 6 6 18" />
      </ToolButton>
    </motion.div>
  );
}

function ToolButton({
  label,
  active,
  onClick,
  children,
}: {
  label: string;
  active?: boolean;
  onClick: () => void;
  children: ReactNode;
}) {
  return (
    <button
      className={styles.tool}
      title={label}
      aria-label={label}
      aria-pressed={active}
      data-active={active ?? false}
      onClick={onClick}
    >
      {children}
    </button>
  );
}

function Icon({ d }: { d: string }) {
  return (
    <svg
      viewBox="0 0 24 24"
      width={15}
      height={15}
      fill="none"
      stroke="currentColor"
      strokeWidth={2.2}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden
    >
      <path d={d} />
    </svg>
  );
}

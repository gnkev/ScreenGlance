import { AnimatePresence, motion } from "motion/react";
import { type ReactNode, useState } from "react";
import { Logo } from "../components/Logo";
import disclaimer from "../../DISCLAIMER.md?raw";
import { Toggle } from "../components/Controls";
import form from "../components/Form.module.css";
import { api } from "../lib/api";
import { setWidgetOptions, showWidget, updateSettings, useWidgetConfig } from "../lib/settings";
import type { AppSettings } from "../types/api";
import styles from "./Onboarding.module.css";

type Step = "welcome" | "setup" | "done";

/**
 * First run (SPEC §13 Phase 6): what ScreenGlance does, the beta disclaimer
 * to accept, then Start with Windows, the widget and OLED care.
 */
export function Onboarding({ settings }: { settings: AppSettings }) {
  const [step, setStep] = useState<Step>(settings.disclaimerAccepted ? "setup" : "welcome");
  const [error, setError] = useState<string | null>(null);
  const fail = (e: unknown) => setError(String(e));

  return (
    <div className={styles.backdrop}>
      <motion.div
        className={styles.dialog}
        role="dialog"
        aria-modal
        aria-labelledby="onboarding-title"
        initial={{ opacity: 0, scale: 0.95, y: 12 }}
        animate={{ opacity: 1, scale: 1, y: 0 }}
      >
        <AnimatePresence mode="wait" initial={false}>
          <motion.div
            key={step}
            className={styles.step}
            initial={{ opacity: 0, x: 24 }}
            animate={{ opacity: 1, x: 0 }}
            exit={{ opacity: 0, x: -24, transition: { duration: 0.12 } }}
          >
            {step === "welcome" && (
              <Welcome
                onAccept={() =>
                  updateSettings({ acceptDisclaimer: true })
                    .then(() => setStep("setup"))
                    .catch(fail)
                }
              />
            )}
            {step === "setup" && <Setup onDone={() => setStep("done")} onError={fail} />}
            {step === "done" && (
              <Done onFinish={() => updateSettings({ onboarded: true }).catch(fail)} />
            )}
          </motion.div>
        </AnimatePresence>
        {error && <p className={`${form.status} ${form.error}`}>{error}</p>}
        <ol className={styles.dots} aria-hidden>
          {(["welcome", "setup", "done"] as const).map((s) => (
            <li key={s} data-active={s === step} />
          ))}
        </ol>
      </motion.div>
    </div>
  );
}

function Welcome({ onAccept }: { onAccept: () => void }) {
  const [accepted, setAccepted] = useState(false);
  return (
    <>
      <header className={styles.hero}>
        <Logo size={64} />
        <div>
          <h1 id="onboarding-title">Welcome to ScreenGlance</h1>
          <p>See where your screen time goes, one app at a time.</p>
        </div>
      </header>
      <ul className={styles.points}>
        <li>
          <strong>Tracks time per app</strong> and how often you open them, from the tray.
        </li>
        <li>
          <strong>Stays on your PC.</strong> No account, no network, no window titles or keystrokes,
          ever.
        </li>
        <li>
          <strong>Beta (0.x).</strong> The numbers are still being checked over time, so take them
          as a good estimate.
        </li>
      </ul>
      <div className={styles.disclaimer} tabIndex={0} aria-label="Disclaimer">
        <MarkdownText text={disclaimer} />
      </div>
      <Toggle
        title="I’ve read the disclaimer and use ScreenGlance at my own risk"
        checked={accepted}
        onChange={setAccepted}
      />
      <div className={form.actions}>
        <button className={form.secondary} onClick={() => void api.quitApp()}>
          Don’t accept and quit
        </button>
        <button className={form.primary} disabled={!accepted} onClick={onAccept}>
          Accept and continue
        </button>
      </div>
    </>
  );
}

function Setup({ onDone, onError }: { onDone: () => void; onError: (e: unknown) => void }) {
  const widget = useWidgetConfig();
  // Spec: "Start with Windows" is on by default after this prompt.
  const [autostart, setAutostart] = useState(true);
  const [showIt, setShowIt] = useState(true);
  const [oled, setOled] = useState(false);

  const next = () => {
    updateSettings({ startWithWindows: autostart })
      .then(() => {
        if (widget && widget.visible !== showIt) showWidget(showIt);
        if (widget && widget.oled !== oled) setWidgetOptions({ oled });
        onDone();
      })
      .catch(onError);
  };

  return (
    <>
      <h2 className={styles.title}>A few choices</h2>
      <p className={styles.lead}>You can change any of these later in Settings.</p>
      <div className={form.form}>
        <Toggle
          title="Start with Windows"
          hint="Starts quietly in the tray when you sign in, so no time goes untracked."
          checked={autostart}
          onChange={setAutostart}
        />
        <Toggle
          title="Show the desktop widget"
          hint="Today's total, your top apps and a daily message, on your desktop. Drag it anywhere."
          checked={showIt}
          onChange={setShowIt}
        />
        <Toggle
          title="I have an OLED screen"
          hint="Turns on OLED care for the widget: it drifts a few pixels, dims when you're not looking and uses pure black."
          checked={oled}
          onChange={setOled}
        />
      </div>
      <div className={form.actions}>
        <span />
        <button className={form.primary} onClick={next}>
          Continue
        </button>
      </div>
    </>
  );
}

function Done({ onFinish }: { onFinish: () => void }) {
  return (
    <>
      <h2 className={styles.title}>You’re all set</h2>
      <ul className={styles.points}>
        <li>
          <strong>ScreenGlance lives in the tray.</strong> Closing this window keeps tracking;
          right-click the tray icon to pause or quit.
        </li>
        <li>
          <strong>Hover the widget</strong> for its toolbar: size, keep on top, ⚙ settings.
        </li>
        <li>
          <strong>Set daily limits</strong> under Limits for an app, a category or your whole PC.
        </li>
      </ul>
      <div className={form.actions}>
        <span />
        <button className={form.primary} onClick={onFinish}>
          Start
        </button>
      </div>
    </>
  );
}

/** Just enough Markdown for DISCLAIMER.md: headings, bullets, bold, links, code. */
function MarkdownText({ text }: { text: string }) {
  const inline = (line: string): ReactNode[] =>
    line
      .replace(/\[([^\]]+)\]\([^)]+\)/g, "$1")
      .split(/(\*\*[^*]+\*\*|`[^`]+`)/g)
      .map((part, i) =>
        part.startsWith("**") ? (
          <strong key={i}>{part.slice(2, -2)}</strong>
        ) : part.startsWith("`") ? (
          <code key={i}>{part.slice(1, -1)}</code>
        ) : (
          part
        ),
      );
  // Paragraphs are separated by blank lines; wrapped lines are joined.
  const blocks = text.trim().split(/\n\s*\n/);
  return (
    <>
      {blocks.map((block, i) => {
        if (block.startsWith("# ")) return <h3 key={i}>{block.slice(2)}</h3>;
        if (block.startsWith("## ")) return <h4 key={i}>{block.slice(3)}</h4>;
        if (block.startsWith("- ")) {
          const items = block
            .split(/\n- /)
            .map((item) => item.replace(/^- /, "").replace(/\n\s*/g, " "));
          return (
            <ul key={i}>
              {items.map((item, j) => (
                <li key={j}>{inline(item)}</li>
              ))}
            </ul>
          );
        }
        const [lead, ...rest] = block.split(/\n- /);
        return (
          <div key={i}>
            <p>{inline(lead.replace(/\n/g, " "))}</p>
            {rest.length > 0 && (
              <ul>
                {rest.map((item, j) => (
                  <li key={j}>{inline(item.replace(/\n\s*/g, " "))}</li>
                ))}
              </ul>
            )}
          </div>
        );
      })}
    </>
  );
}

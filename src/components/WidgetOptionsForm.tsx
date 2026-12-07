import { DIM_AFTER_CHOICES, SIZE_LABELS, setWidgetOptions } from "../lib/settings";
import type { WidgetConfig, WidgetSize } from "../types/api";
import { Segmented, Toggle } from "./Controls";
import styles from "./Form.module.css";

const SIZES: WidgetSize[] = ["small", "medium", "large"];
const TOP_APPS = [1, 2, 3, 4, 5].map((n) => ({ value: n, label: String(n) }));
const DIM_PERCENTS = [10, 20, 30, 40, 50, 60, 70, 80, 90];

/**
 * The widget's options. Used on the Settings screen and, `compact`, in the
 * widget's own settings panel (shorter labels, no explanations).
 */
export function WidgetOptionsForm({
  config,
  compact = false,
}: {
  config: WidgetConfig;
  compact?: boolean;
}) {
  const hint = (text: string) => (compact ? undefined : text);
  return (
    <div className={styles.form} data-compact={compact}>
      <div className={styles.field}>
        <span>Size</span>
        <Segmented
          label="Widget size"
          value={config.size}
          options={SIZES.map((size) => ({ value: size, label: SIZE_LABELS[size] }))}
          onChange={(size) => setWidgetOptions({ size })}
        />
      </div>

      <Toggle
        title="Keep on top"
        hint={hint(
          "Off: it sits on the desktop and goes behind your windows when you click one of them.",
        )}
        checked={config.mode === "top"}
        onChange={(on) => setWidgetOptions({ mode: on ? "top" : "desktop" })}
      />

      <Toggle
        title="Daily message"
        hint={hint(
          "A greeting and a line about your day, new each morning, afternoon and evening.",
        )}
        checked={config.showMessage}
        onChange={(showMessage) => setWidgetOptions({ showMessage })}
      />

      <div className={styles.field}>
        <span>Top apps shown</span>
        <Segmented
          label="Top apps shown"
          value={config.topApps}
          options={TOP_APPS}
          disabled={config.size === "small"}
          onChange={(topApps) => setWidgetOptions({ topApps })}
        />
        {!compact && config.size === "small" && (
          <small className={styles.note}>The small size shows only your total.</small>
        )}
      </div>

      <Toggle
        title="OLED care"
        hint={hint("Helps avoid burn-in on OLED screens. Fine-tune it below.")}
        checked={config.oled}
        onChange={(oled) => setWidgetOptions({ oled })}
      />

      {config.oled && (
        <div className={styles.indent}>
          <Toggle
            title="Drift a few pixels"
            hint={hint("Moves the widget slightly every 5 minutes.")}
            checked={config.oledShift}
            onChange={(oledShift) => setWidgetOptions({ oledShift })}
          />
          <div className={styles.pair}>
            <label className={styles.field}>
              <span>Dim after</span>
              <select
                value={config.oledDimAfterSec}
                onChange={(e) => setWidgetOptions({ oledDimAfterSec: Number(e.target.value) })}
              >
                {DIM_AFTER_CHOICES.map((choice) => (
                  <option key={choice.sec} value={choice.sec}>
                    {choice.label}
                  </option>
                ))}
              </select>
            </label>
            <label className={styles.field}>
              <span>Dim to</span>
              <select
                value={config.oledDimPercent}
                disabled={config.oledDimAfterSec === 0}
                onChange={(e) => setWidgetOptions({ oledDimPercent: Number(e.target.value) })}
              >
                {DIM_PERCENTS.map((percent) => (
                  <option key={percent} value={percent}>
                    {percent}%
                  </option>
                ))}
              </select>
            </label>
          </div>
          {!compact && (
            <small className={styles.note}>
              Dimming starts when the mouse hasn't been over the widget for a while, and stops as
              soon as you hover it.
            </small>
          )}
          <Toggle
            title="Pure black background"
            hint={hint("In dark mode, so the pixels around the text are fully off.")}
            checked={config.oledBlack}
            onChange={(oledBlack) => setWidgetOptions({ oledBlack })}
          />
        </div>
      )}
    </div>
  );
}

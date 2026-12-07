import { AnimatePresence, motion } from "motion/react";
import type { RefObject } from "react";
import { AppIcon } from "../AppIcon";
import styles from "./Tooltip.module.css";
import { type TooltipState, tooltipTransform } from "./useTooltip";

interface Props {
  state: TooltipState | null;
  nodeRef: RefObject<HTMLDivElement | null>;
}

export function Tooltip({ state, nodeRef }: Props) {
  return (
    <div
      ref={nodeRef}
      className={styles.anchor}
      style={state ? { transform: tooltipTransform(state.x, state.y) } : undefined}
    >
      <div className={styles.offset}>
        <AnimatePresence>
          {state && (
            <motion.div
              key="tooltip"
              className={styles.tooltip}
              data-kind={state.content.kind}
              initial={{ opacity: 0, scale: 0.9, y: 6 }}
              animate={{ opacity: 1, scale: 1, y: 0 }}
              exit={{ opacity: 0, scale: 0.9, transition: { duration: 0.1 } }}
            >
              <div className={styles.title}>{state.content.title}</div>
              <div className={styles.subtitle}>{state.content.subtitle}</div>
              {state.content.lines.length > 0 && (
                <ul className={styles.lines}>
                  {state.content.lines.map((line, i) => (
                    <li key={`${i}-${line.text}`} className={styles.line}>
                      {line.app && <AppIcon app={line.app} size={16} />}
                      {line.color && (
                        <i className={styles.swatch} style={{ background: line.color }} />
                      )}
                      <span>{line.text}</span>
                    </li>
                  ))}
                </ul>
              )}
            </motion.div>
          )}
        </AnimatePresence>
      </div>
    </div>
  );
}

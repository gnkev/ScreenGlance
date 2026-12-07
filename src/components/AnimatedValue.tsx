import { animate, motion, useMotionValue, useReducedMotion, useTransform } from "motion/react";
import { useEffect } from "react";
import { formatDuration } from "../lib/format";

interface Props {
  value: number;
  /** `duration`: seconds shown as "1h 5m"; `count`: a whole number. */
  kind?: "duration" | "count";
  className?: string;
}

/**
 * A number that counts up (or down) to its new value (SPEC §9). The text is
 * driven by a motion value, so the animation itself never re-renders React.
 */
export function AnimatedValue({ value, kind = "duration", className }: Props) {
  const current = useMotionValue(0);
  const text = useTransform(current, (v) =>
    kind === "duration" ? formatDuration(Math.round(v)) : String(Math.round(v)),
  );
  const reduce = useReducedMotion();

  useEffect(() => {
    if (reduce) {
      current.set(value);
      return;
    }
    // Longer count-up the first time, short glide for live updates.
    const controls = animate(current, value, {
      duration: current.get() === 0 ? 0.9 : 0.4,
      ease: "easeOut",
    });
    return () => controls.stop();
  }, [value, current, reduce]);

  return <motion.span className={className}>{text}</motion.span>;
}

import { MotionConfig, useReducedMotion } from "motion/react";
import type { ReactNode } from "react";
import { fade, spring } from "../lib/motion";

/**
 * Springs everywhere, except when Windows "Animation effects" is off (it
 * reaches the page as prefers-reduced-motion): then quick fades instead, and
 * reducedMotion="user" also turns off movement and layout animations.
 */
export function MotionRoot({ children }: { children: ReactNode }) {
  const reduce = useReducedMotion();
  return (
    <MotionConfig transition={reduce ? fade : spring} reducedMotion="user">
      {children}
    </MotionConfig>
  );
}

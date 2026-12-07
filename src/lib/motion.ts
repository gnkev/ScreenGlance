import type { Transition } from "motion/react";

/** Default spring for everything that moves (SPEC §9). */
export const spring: Transition = { type: "spring", stiffness: 300, damping: 20 };

/** Used instead of springs when the OS asks for reduced motion. */
export const fade: Transition = { type: "tween", duration: 0.15 };

/** Delay for the i-th item of a list that enters staggered (40 ms apart). */
export const stagger = (i: number) => Math.min(i, 12) * 0.04;

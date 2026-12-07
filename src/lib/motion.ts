import type { Transition } from "motion/react";

/** Default spring for everything that moves (SPEC §9). */
export const spring: Transition = { type: "spring", stiffness: 300, damping: 20 };

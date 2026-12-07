import { type MouseEvent, useCallback, useRef, useState } from "react";
import type { AppIconSource } from "../../types/api";

export interface TooltipLine {
  text: string;
  /** Shows the app's icon before the text. */
  app?: AppIconSource;
  /** Shows a colour swatch before the text (e.g. a category). */
  color?: string;
}

export interface TooltipContent {
  kind: "active" | "idle";
  title: string;
  subtitle: string;
  lines: TooltipLine[];
}

export interface TooltipState {
  content: TooltipContent;
  x: number;
  y: number;
}

export interface TooltipHandlers {
  onMouseEnter: (e: MouseEvent) => void;
  onMouseMove: (e: MouseEvent) => void;
  onMouseLeave: () => void;
}

export type TooltipBinder = (content: TooltipContent) => TooltipHandlers;

/** Half the tooltip's max width plus a small margin from the window edge. */
const HALF_WIDTH = 152;

/** CSS transform that puts the tooltip at the cursor, kept inside the window. */
export function tooltipTransform(x: number, y: number): string {
  const clampedX = Math.min(Math.max(x, HALF_WIDTH), window.innerWidth - HALF_WIDTH);
  return `translate(${clampedX}px, ${Math.max(y, 120)}px)`;
}

/**
 * One shared hover tooltip. `bind(content)` returns mouse handlers to spread
 * on any element. Entering an element re-renders once; moving within it
 * updates the tooltip's position directly, without re-rendering React.
 */
export function useTooltip() {
  const [state, setState] = useState<TooltipState | null>(null);
  const nodeRef = useRef<HTMLDivElement>(null);

  const bind = useCallback<TooltipBinder>(
    (content) => ({
      onMouseEnter: (e) => setState({ content, x: e.clientX, y: e.clientY }),
      onMouseMove: (e) => {
        if (nodeRef.current)
          nodeRef.current.style.transform = tooltipTransform(e.clientX, e.clientY);
      },
      onMouseLeave: () => setState(null),
    }),
    [],
  );

  return { bind, state, nodeRef };
}

import { createContext, useContext } from "react";

/** The screens. No router library: there are only a handful, and none need URLs. */
export type Route =
  | { name: "today" }
  | { name: "week" }
  | { name: "apps" }
  | { name: "limits" }
  | { name: "app"; appId: number };

export interface Navigation {
  route: Route;
  navigate: (route: Route) => void;
  /** Back to where the current screen was opened from. */
  back: () => void;
}

export const NavigationContext = createContext<Navigation | null>(null);

export function useNavigation(): Navigation {
  const navigation = useContext(NavigationContext);
  if (!navigation) throw new Error("useNavigation outside NavigationContext");
  return navigation;
}

/** Stable key per screen, for animating between them. */
export const routeKey = (route: Route) =>
  route.name === "app" ? `app-${route.appId}` : route.name;

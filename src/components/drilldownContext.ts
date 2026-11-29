import { createContext, useContext } from 'react';

export interface DrilldownMenuContextType {
  /** Labels drilled into so far, relative to the current nesting level (shifts by one per SubMenu). */
  path: string[];
  /** Navigate one level deeper, relative to the root. */
  enter: (label: string) => void;
  /** Navigate one level back, relative to the root. */
  back: () => void;
}

export const DrilldownMenuContext = createContext<DrilldownMenuContextType | null>(null);

export function useDrilldown(): DrilldownMenuContextType {
  const ctx = useContext(DrilldownMenuContext);
  if (!ctx) throw new Error('useDrilldown must be used inside <DrilldownMenu>');
  return ctx;
}

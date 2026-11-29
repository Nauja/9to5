import { useEffect, useState } from 'react';
import type { ReactNode } from 'react';
import { DrilldownMenuContext } from './drilldownContext';
import { visibleChildren } from './SubMenu';

interface DrilldownMenuProps {
  show: boolean;
  children: ReactNode;
}

/**
 * Root of a drilldown menu: just holds the navigation path and resets it whenever the dropdown
 * closes. All the actual pane-switching happens in `SubMenu`, recursively, so every level stays
 * genuinely mounted while it's on the active path — its content re-renders normally instead of
 * being frozen as a snapshot from the moment the user navigated into it. Plain (non-`SubMenu`)
 * top-level items — e.g. "Follow cursor" next to the "Day value" submenu — are hidden while
 * something is drilled into, the same way `SubMenu` hides its own non-matching siblings.
 */
export function DrilldownMenu({ show, children }: DrilldownMenuProps) {
  const [path, setPath] = useState<string[]>([]);

  useEffect(() => {
    if (!show) setPath([]);
  }, [show]);

  const enter = (label: string) => setPath((p) => [...p, label]);
  const back = () => setPath((p) => p.slice(0, -1));

  return (
    <DrilldownMenuContext.Provider value={{ path, enter, back }}>
      {visibleChildren(children, path)}
    </DrilldownMenuContext.Provider>
  );
}

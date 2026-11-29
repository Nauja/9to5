/* eslint-disable react-refresh/only-export-components -- visibleChildren and SubMenu reference
   each other (the filter needs SubMenu's identity; SubMenu needs the filter for its own
   children), so they have to live in one file. */
import { Children, isValidElement, type ReactNode } from 'react';
import { Dropdown } from 'react-bootstrap';
import { DrilldownMenuContext, useDrilldown } from './drilldownContext';

interface SubMenuProps {
  label: string;
  description?: string;
  children: ReactNode;
  disabled?: boolean;
}

/**
 * When something is drilled into among `children`, hide every direct sibling except `SubMenu`s
 * (each of those decides its own visibility by comparing its own label to the active path, so
 * passing them all through is safe — only the matching one ends up showing anything). A plain,
 * non-`SubMenu` child (e.g. a wrapper component that renders its own nested `SubMenu`s once
 * mounted, like `SamplesView`) is left alone whenever no *direct* `SubMenu` sibling matches the
 * active path — that's the signal the target lives deeper, inside that child, not among us.
 */
export function visibleChildren(children: ReactNode, path: string[]): ReactNode {
  if (path.length === 0) return children;
  const arr = Children.toArray(children);
  const hasDirectMatch = arr.some(
    (c) => isValidElement(c) && c.type === SubMenu && (c.props as SubMenuProps).label === path[0],
  );
  if (!hasDirectMatch) return children;
  return arr.filter((c) => isValidElement(c) && c.type === SubMenu);
}

export function SubMenu({ label, description, children, disabled }: SubMenuProps) {
  const { path, enter, back } = useDrilldown();
  const [head, ...rest] = path;

  if (head === undefined) {
    // Nothing drilled into at this level — show the normal nav item.
    return (
      <Dropdown.Item
        className="dropdown-nav-next"
        disabled={disabled}
        onClick={() => enter(label)}
      >
        <div className="dropdown-nav-text">
          <span className="x-name">{label}</span>
          {description && <span className="x-blurb">{description}</span>}
        </div>
        <span className="dropdown-nav-caret">›</span>
      </Dropdown.Item>
    );
  }

  if (head !== label) {
    // A sibling is the active branch — nothing of ours is visible or on the path.
    return null;
  }

  // We're the active branch: show the back header, then render our own children live (not a
  // frozen snapshot), narrowing the path so any nested SubMenu inside sees the remaining path.
  return (
    <DrilldownMenuContext.Provider value={{ path: rest, enter, back }}>
      <Dropdown.Item className="dropdown-nav-back" onClick={back}>
        <span className="dropdown-nav-caret">‹</span>
        <span className="dropdown-nav-text">
          <span className="x-name">{label}</span>
        </span>
      </Dropdown.Item>
      <Dropdown.Divider />
      {visibleChildren(children, rest)}
    </DrilldownMenuContext.Provider>
  );
}

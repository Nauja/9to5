import { Form } from 'react-bootstrap';

/**
 * Toggle list for schedule dependencies (`schedules:` header). Catalog entries are
 * passed in by the caller — the player no longer keeps a pre-1970 library overlay.
 */
export function LibraryToggleList({
  catalog,
  enabled,
  onToggle,
  readOnly = false,
}: {
  catalog: readonly { slug: string; name: string; author?: string; blurb?: string }[];
  enabled: readonly string[];
  onToggle: (slug: string, on: boolean) => void;
  readOnly?: boolean;
}) {
  if (catalog.length === 0) {
    return (
      <p className="lib-intro">
        No coworker schedules available. Declare dependencies with a{' '}
        <code>schedules:</code> header in the source.
      </p>
    );
  }

  return (
    <Form className={readOnly ? 'libraries-readonly' : undefined}>
      {catalog.map((lib) => (
        <Form.Group key={lib.slug} className="lib-row">
          <Form.Check
            type="switch"
            id={`lib-${lib.slug}`}
            tabIndex={readOnly ? -1 : undefined}
            disabled={readOnly}
            checked={enabled.includes(lib.slug)}
            onChange={(e) => !readOnly && onToggle(lib.slug, e.target.checked)}
            label={
              <span className="lib-label">
                <span className="lib-head">
                  <span className="lib-title">
                    <span className="lib-name">{lib.name}</span>
                    {lib.author && <span className="lib-author">by {lib.author}</span>}
                  </span>
                </span>
                {lib.blurb && <span className="lib-blurb">{lib.blurb}</span>}
              </span>
            }
          />
        </Form.Group>
      ))}
    </Form>
  );
}

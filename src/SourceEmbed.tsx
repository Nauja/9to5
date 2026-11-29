import { useEffect, useRef, useState } from 'react';

const basePath = process.env.NEXT_PUBLIC_BASE_PATH ?? '';

function sourceEmbedUrl(source: string, title: string): string {
  const query = new URLSearchParams({ source, title });
  return `${basePath}/embed/source/?${query.toString()}`;
}

/** Render highlighted source through the site's standalone source embed URL. */
export function SourceEmbed({
  source,
  title,
  className,
}: {
  source: string;
  title: string;
  className?: string;
}) {
  const frame = useRef<HTMLIFrameElement>(null);
  const [height, setHeight] = useState(() => Math.max(100, source.split('\n').length * 20 + 65));
  const url = sourceEmbedUrl(source, title);

  useEffect(() => {
    const onMessage = (event: MessageEvent) => {
      if (event.source !== frame.current?.contentWindow) return;
      if (event.data?.type !== '9to5-source-embed-resize') return;
      if (typeof event.data.height !== 'number') return;
      setHeight(Math.max(1, Math.ceil(event.data.height)));
    };
    window.addEventListener('message', onMessage);
    return () => window.removeEventListener('message', onMessage);
  }, []);

  return (
    <iframe
      ref={frame}
      src={url}
      title={`${title} source code`}
      className={className}
      height={height}
      scrolling="no"
      loading="lazy"
    />
  );
}

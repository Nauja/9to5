import { DeferredProgramPlayer } from './DeferredProgramPlayer';

const base = process.env.NEXT_PUBLIC_BASE_PATH ?? '';

export function ScheduleEditorPage({
  title,
  source,
}: { title: string; source: string }) {
  return (
    <main className="container py-5" style={{ maxWidth: 900 }}>
      <p><a href={`${base}/`}>9to5</a> · <a href={`${base}/docs/`}>Documentation</a></p>
      <h1>{title}</h1>
      <DeferredProgramPlayer schedule={source} />
    </main>
  );
}

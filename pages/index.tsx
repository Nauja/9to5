import { readFileSync, readdirSync } from 'node:fs';
import path from 'node:path';
import { useEffect } from 'react';
import Head from 'next/head';
import { useRouter } from 'next/router';
import type { GetStaticProps } from 'next';
import { Nav, Navbar } from 'react-bootstrap';
import { parse as parseYaml } from 'yaml';
import {
  Apple,
  ArrowDown,
  Discord,
  FileEarmarkTextFill,
  Github,
  Ubuntu,
  Windows,
} from 'react-bootstrap-icons';
import { DeferredProgramPlayer } from '../src/DeferredProgramPlayer';
import { DownloadSection } from '../src/DownloadSection';
import { renderMarkdown } from '../src/docs/markdown';
import { SourceEmbed } from '../src/SourceEmbed';
import { SourceBox } from '../src/SourceBox';
import {
  FeatureExample,
  FeatureExamplePair,
} from '../src/FeatureCalendar';
import styles from '../styles/Home.module.css';

/** Home hero sample: `public/examples/hello.9t5`. */
const HERO_EXAMPLE_SLUG = 'hello';

/** Strip schedule front matter so the lightweight source embed shows the example body. */
function sourceBody(source: string): string {
  const trimmed = source.replace(/^\uFEFF/, '');
  const match = /^([\s\S]*?)\n---\s*\n([\s\S]*)$/.exec(trimmed);
  return match ? match[2] : trimmed;
}

type HomeProps = {
  program: string;
  assemblerProgram: string;
  typesProgram: string;
  embeddedProgram: string;
  examples: { slug: string; name: string; program: string }[];
  /** Title of the latest GitHub release, when available at build time. */
  releaseTitle: string;
  /** URL of the latest release, or the releases page for the preview. */
  releaseUrl: string;
  /** Markdown body of the latest GitHub release. */
  releaseDescription: string;
  /** ISO timestamp when this static page was generated. */
  builtAt: string;
};

function formatBuildTime(iso: string): string {
  const d = new Date(iso);
  return new Intl.DateTimeFormat('en-GB', {
    year: 'numeric',
    month: 'short',
    day: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
    hour12: false,
    timeZone: 'UTC',
    timeZoneName: 'short',
  }).format(d);
}

function UsageCode({ children }: { children: string }) {
  return (
    <SourceBox
      allowCopy
      copyText={children}
      className={styles.sourceUsageBox}
    >
      <pre className={styles.usageCode}>{children}</pre>
    </SourceBox>
  );
}

function FeatureSource({ filename, program }: { filename: string; program: string }) {
  return (
    <SourceEmbed
      title={filename}
      source={sourceBody(program)}
      className={styles.featureSourceEmbed}
    />
  );
}

export const getStaticProps: GetStaticProps<HomeProps> = async () => {
  const mockReleaseTitle = 'Preview release';
  const mockReleaseUrl = `https://github.com/${process.env.GITHUB_REPOSITORY || 'Nauja/9to5'}/releases`;
  let releaseTitle = mockReleaseTitle;
  let releaseUrl = mockReleaseUrl;
  const mockReleaseDescription =
    '- No published release is available yet.\n- Release notes will appear here when one is published.';
  let releaseDescription = mockReleaseDescription;
  const releaseRepository = process.env.GITHUB_REPOSITORY || 'Nauja/9to5';
  try {
    const response = await fetch(
      `https://api.github.com/repos/${releaseRepository}/releases/latest`,
      {
        headers: {
          Accept: 'application/vnd.github+json',
          ...(process.env.GITHUB_TOKEN
            ? { Authorization: `Bearer ${process.env.GITHUB_TOKEN}` }
            : {}),
        },
      },
    );
    if (response.ok) {
      const release = (await response.json()) as {
        name?: string | null;
        tag_name?: string;
        body?: string | null;
        html_url?: string;
      };
      releaseTitle = release.name || release.tag_name || mockReleaseTitle;
      releaseUrl = release.html_url || releaseUrl;
      releaseDescription = release.body || mockReleaseDescription;
    }
  } catch {
    // Keep static builds working when GitHub's release API is unavailable.
  }

  const examplesDir = path.join(process.cwd(), 'public', 'examples');
  const assemblerProgram = readFileSync(
    path.join(examplesDir, 'assembler.9t5'),
    'utf8',
  );
  const typesProgram = readFileSync(
    path.join(examplesDir, 'records.9t5'),
    'utf8',
  );
  const embeddedProgram = readFileSync(
    path.join(examplesDir, 'blink.9t5'),
    'utf8',
  );
  const program = readFileSync(
    path.join(examplesDir, `${HERO_EXAMPLE_SLUG}.9t5`),
    'utf8',
  );
  const examples = readdirSync(examplesDir)
    .filter(
      (filename) =>
        filename.endsWith('.9t5') &&
        filename !== 'assembler.9t5' &&
        filename !== 'blink.9t5',
    )
    .sort((a, b) => a.localeCompare(b))
    .map((filename) => {
      const source = readFileSync(path.join(examplesDir, filename), 'utf8');
      const header = /^([\s\S]*?)\n---\s*(?:\r?\n|$)/.exec(source)?.[1] ?? '';
      const metadata = (header ? parseYaml(header) : {}) as { name?: unknown };
      const slug = filename.slice(0, -'.9t5'.length);
      return { slug, name: String(metadata.name ?? slug), program: source };
    });
  return {
    props: {
      program,
      assemblerProgram,
      typesProgram,
      embeddedProgram,
      examples,
      releaseTitle,
      releaseUrl,
      releaseDescription,
      builtAt: new Date().toISOString(),
    },
  };
};

export default function Home({
  program,
  assemblerProgram,
  typesProgram,
  embeddedProgram,
  examples,
  releaseTitle,
  releaseUrl,
  releaseDescription,
  builtAt,
}: HomeProps) {
  const base = process.env.NEXT_PUBLIC_BASE_PATH ?? '';
  const websiteBase = `https://nauja.github.io${base || '/9to5'}`;
  const router = useRouter();

  // Legacy deep links lived on `/?program=` / `/?p=`; send them to the editor.
  useEffect(() => {
    if (!router.isReady) return;
    const { program: qProgram, p, d } = router.query;
    if (qProgram == null && p == null) return;
    const params = new URLSearchParams();
    if (typeof qProgram === 'string') params.set('program', qProgram);
    if (typeof p === 'string') params.set('p', p);
    if (typeof d === 'string') params.set('d', d);
    void router.replace(`/editor?${params.toString()}`);
  }, [router]);

  return (
    <main className={`${styles.page} container-xl`} id="top">
      <Head>
        <title>9to5 - The calendar is the computer</title>
        <meta
          name="description"
          content="9to5 is an esoteric language and a 7-bit CPU where programs are calendars and working hours are the instruction stream."
        />
      </Head>

      <section className={styles.hero} aria-label="9to5">
        <div className={styles.heroCopy}>
          <div className={styles.titleBlock}>
            <h1 className={styles.brand}>9to5</h1>
            <div className={styles.titleRow}>
              <p className={styles.tagline}>Department of Scheduled Computation</p>
              <a className={styles.tryIt} href="#try">
                Run It
                <ArrowDown aria-hidden />
              </a>
            </div>
          </div>
        </div>

        <div className={styles.heroVisual} id="try">
          <div className={styles.heroStage}>
            <div className={styles.heroPlayer}>
              <DeferredProgramPlayer
                schedule={program}
                scheduleUrls={Object.fromEntries(
                  examples.map((example) => [
                    example.name,
                    `${base}/examples/${encodeURIComponent(example.slug)}.9t5`,
                  ] as const),
                )}
                initialScheduleName={examples.find((example) => example.slug === HERO_EXAMPLE_SLUG)?.name}
                initialView="source"
                allowSourceEdits
                schedulesBaseUrl={`${base}/schedules`}
                variant="hero"
              />
            </div>
          </div>
        </div>
      </section>

      <Navbar
        expand="lg"
        variant="light"
        sticky="top"
        collapseOnSelect
        className={styles.siteNav}
        aria-label="Site navigation"
      >
        <Navbar.Brand className={styles.navBrand} href={`${base}/`}>
          9to5
        </Navbar.Brand>
        <Navbar.Toggle aria-controls="site-navigation-links" aria-label="Toggle navigation">
          <span className="navbar-toggler-icon" />
        </Navbar.Toggle>
        <Navbar.Collapse id="site-navigation-links">
          <Nav className={`${styles.navLinks} navbar-nav`}>
            <Nav.Link href="#language">Features</Nav.Link>
            <Nav.Link href="#download">Download</Nav.Link>
            <Nav.Link href="#usage">Usage</Nav.Link>
            <Nav.Link href={`${base}/docs/`}>Docs</Nav.Link>
            <Nav.Link href={`${base}/9to5_instruction_set.html`}>Instruction Set</Nav.Link>
            <Nav.Link
              className={styles.githubLink}
              href="https://discord.gg/8UdeCE74ug"
              title="Join the 9to5 Discord server"
              aria-label="9to5 on Discord"
              target="_blank"
              rel="noreferrer"
            >
              <span>Discord</span>
              <Discord aria-hidden />
            </Nav.Link>
            <Nav.Link
              className={styles.githubLink}
              href="https://github.com/Nauja/9to5"
              title="Source on GitHub"
              aria-label="Nauja/9to5 on GitHub"
            >
              <span>Nauja/9to5</span>
              <Github aria-hidden />
            </Nav.Link>
          </Nav>
        </Navbar.Collapse>
      </Navbar>

      <section
        className={styles.features}
        id="language"
        aria-label="Language features"
      >
        <h2>The calendar is the computer</h2>
        <p className={styles.featuresLead}>
          9to5 is an esoteric language and a general-purpose 7-bit CPU where scheduling is
          programming: events are instructions, days are memory, labels are
          variables, and the workweek is the address space.
        </p>
        <ul className={styles.featureList}>
          <SourceBox as="li" title="Days are bytes" className={styles.featurePanel}>
            <p className={styles.featureBody}>
              Each day has seven working-hour slots. A day’s value is the
              seven-bit presence mask of its events.
            </p>
            <FeatureExample
              caption="Presence mask"
              days={[
                { label: '27 Oct', pattern: 'A-B--C--' },
                { label: '28 Oct', pattern: '-D--E-F-' },
                { label: '29 Oct', pattern: 'G---H---' },
              ]}
            />
          </SourceBox>
          <SourceBox as="li" title="Labels are addresses" className={styles.featurePanel}>
            <p className={styles.featureBody}>
              Name a day and jump to it. Schedule-qualified labels point across
              calendars without raw dates.
            </p>
            <FeatureExamplePair
              beforeLabel="From"
              afterLabel="To"
              before={[{ label: 'Mon', pattern: 'J-------', cursor: 0 }]}
              after={[{ label: 'Loop', pattern: '----A---', cursor: 4 }]}
            />
          </SourceBox>
          <SourceBox as="li" title="Events are instructions" className={styles.featurePanel}>
            <p className={styles.featureBody}>
              The CPU executes each event in time order, treating its title as
              the instruction to run.
            </p>
            <FeatureExample
              caption="Execution order"
              days={[
                { label: 'Mon', pattern: '1-2-----', cursor: 0 },
                { label: 'Tue', pattern: '--3-4---' },
                { label: 'Wed', pattern: '-5---6-7' },
              ]}
            />
          </SourceBox>
        </ul>
      </section>

      <section className={styles.assemblerIntro} aria-labelledby="assembler-title">
        <div className={styles.assemblerCopy}>
          <h2 className={styles.assemblerTitle} id="assembler-title">
            An assembler-like language
          </h2>
          <p>
            Inspired by the 6502, 9to5 keeps instructions explicit and control
            flow close to the machine. It uses a seven-bit CPU whose
            memory and instruction slots are laid out on a calendar, rather
            than around byte-addressed memory. The language aims to stay close
            to that machine, so each opcode should feel like it counts.
          </p>
          <p>
            Alongside low-cost staples like <code>handoff Loop</code>, 9to5 has
            combined forms uncommon on traditional CPUs, like{' '}
            <code>handoff Loop if == Value</code>: easier to write, but larger in
            the program image.
          </p>
        </div>
        <FeatureSource filename="assembler.9t5" program={assemblerProgram} />
      </section>

      <section className={styles.typesIntro} aria-labelledby="types-title">
        <FeatureSource filename="records.9t5" program={typesProgram} />
        <div className={styles.typesCopy}>
          <h2 className={styles.assemblerTitle} id="types-title">
            With typed labels
          </h2>
          <p>
            Inspired by C, 9to5 uses declared labels as variables and pointers
            to refer directly to memory. Records work like C structs, with
            named, typed fields laid out consecutively. Type checks and
            implicit casts help prevent errors: a number pushed onto the stack
            with{' '}
            <code>shelve</code> carries its type and can be converted to another
            numeric type when popped with <code>unshelve</code>, with width
            conversion that protects neighboring memory.
          </p>
          <p>
            The goal is C-like zero-overhead typing: types describe memory
            layout, without classes, function objects, or inheritance.
          </p>
        </div>
      </section>

      <section className={styles.assemblerIntro} aria-labelledby="embedded-title">
        <div className={styles.assemblerCopy}>
          <h2 className={styles.assemblerTitle} id="embedded-title">
            Designed for embedded systems
          </h2>
          <p>
            9to5 can run on the Raspberry Pi Pico and, like Lua, can be embedded
            in a host program or run on the web. SCK produces compact calendars
            for memory-constrained devices, compiling source into compact
            bytecode so firmware does not need to carry a parser or syntax tree
            at runtime.
          </p>
          <p>
            Each calendar has fixed sections: metadata, type descriptors and
            spans, labels, then an arena for opcodes, the program map, and data.
          </p>
        </div>
        <FeatureSource filename="blink.9t5" program={embeddedProgram} />
      </section>

      <section className={styles.downloads} id="download" aria-label="Download">
        <h2>Download</h2>
        <p className={styles.featuresLead}>Choose the build that fits your setup.</p>
        <p className={styles.releaseTitle}>
          <a href={releaseUrl} target="_blank" rel="noreferrer">
            {releaseTitle}
          </a>
        </p>
        {releaseDescription && (
          <div
            className={styles.releaseDescription}
            dangerouslySetInnerHTML={{
              __html: renderMarkdown('release', releaseDescription).html,
            }}
          />
        )}
        <div className={styles.downloadVariants}>
          <DownloadSection
            title="9to5 CLI"
            description={<>Portable cross-platform CLI build. Run calendar programs and display in the terminal. Download the binary and run it directly.</>}
            platforms={[
              { name: 'Linux', icon: <Ubuntu className={styles.downloadIcon} aria-hidden />, href: process.env.NEXT_PUBLIC_DOWNLOAD_URL_LINUX || undefined },
              { name: 'macOS', icon: <Apple className={styles.downloadIcon} aria-hidden />, href: process.env.NEXT_PUBLIC_DOWNLOAD_URL_MACOS || undefined },
              { name: 'Windows', icon: <Windows className={styles.downloadIcon} aria-hidden />, href: process.env.NEXT_PUBLIC_DOWNLOAD_URL_WINDOWS || undefined },
            ]}
          />
          <DownloadSection
            title="9to5 CLI (Slim)"
            description={<>Minimal cross-platform CLI build without TUI or SCK. Runs <code>.9t5c</code> packages and PNG calendars. Download the standalone binary and run it directly.</>}
            platforms={[
              { name: 'Linux', icon: <Ubuntu className={styles.downloadIcon} aria-hidden />, href: process.env.NEXT_PUBLIC_DOWNLOAD_URL_LINUX_SLIM || undefined },
              { name: 'macOS', icon: <Apple className={styles.downloadIcon} aria-hidden />, href: process.env.NEXT_PUBLIC_DOWNLOAD_URL_MACOS_SLIM || undefined },
              { name: 'Windows', icon: <Windows className={styles.downloadIcon} aria-hidden />, href: process.env.NEXT_PUBLIC_DOWNLOAD_URL_WINDOWS_SLIM || undefined },
            ]}
          />
          <DownloadSection
            title="9to5-sck"
            description={<>Compile <code>.9t5</code> source, pack and unpack <code>.9t5c</code> packages, and convert calendar PNGs. Use it as a standalone tool without the full CLI or TUI.</>}
            platforms={[
              { name: 'Linux', icon: <Ubuntu className={styles.downloadIcon} aria-hidden />, href: process.env.NEXT_PUBLIC_DOWNLOAD_URL_SCK_LINUX || undefined },
              { name: 'macOS', icon: <Apple className={styles.downloadIcon} aria-hidden />, href: process.env.NEXT_PUBLIC_DOWNLOAD_URL_SCK_MACOS || undefined },
              { name: 'Windows', icon: <Windows className={styles.downloadIcon} aria-hidden />, href: process.env.NEXT_PUBLIC_DOWNLOAD_URL_SCK_WINDOWS || undefined },
            ]}
          />
        </div>
        <p className={styles.allReleases}>
          <a href="https://github.com/Nauja/9to5/releases" target="_blank" rel="noreferrer">
            All releases
          </a>
        </p>
        <ul className={`${styles.featureList} ${styles.featureListFour}`}>
          <SourceBox as="li" title="Run schedules" className={styles.featurePanel}>
            <p className={styles.featureBody}>
              Execute text programs, PNG calendars, or <code>.9t5c</code> packages
              from the terminal: step through the workweek and print the tape.
            </p>
          </SourceBox>
          <SourceBox as="li" title="Open in the TUI" className={styles.featurePanel}>
            <p className={styles.featureBody}>
              Browse the calendar interactively: inspect days, labels, and the
              printer while you step the program.
            </p>
          </SourceBox>
          <SourceBox as="li" title="Pack and share" className={styles.featurePanel}>
            <p className={styles.featureBody}>
              Bundle a program and its schedules into a <code>.9t5c</code> package
              or a PNG calendar others can run with one command.
            </p>
          </SourceBox>
          <SourceBox as="li" title="Open source" className={styles.featurePanel}>
            <p className={styles.featureBody}>
              Language, CLI, and docs are free to read, run, and fork. See the code
              on{' '}
              <a href="https://github.com/Nauja/9to5">GitHub</a>.
            </p>
          </SourceBox>
        </ul>

      </section>

      <section className={styles.usage} id="usage" aria-label="Usage">
        <h2>Usage</h2>
        <p className={styles.sectionLead}>
          You can run the Hello world example straight from its URL:
        </p>
        <UsageCode>{`9to5 run ${websiteBase}/examples/${HERO_EXAMPLE_SLUG}.9t5`}</UsageCode>
        <p className={styles.sectionLead}>
          Or download it and run the file locally:
        </p>
        <UsageCode>{`curl -fsSL -O ${websiteBase}/examples/${HERO_EXAMPLE_SLUG}.9t5
9to5 run hello.9t5`}</UsageCode>
        <p className={styles.sectionLead}>
          That runs the program instantly in pure CLI mode until it halts. You
          can also open a TUI to visualize the calendar and step through
          execution. This is where the calendar concept becomes the most
          interesting:
        </p>
        <UsageCode>{`9to5 open hello.9t5`}</UsageCode>
        <p className={styles.sectionLead}>
          A program can be packed as a PNG representation of the calendar and
          run:
        </p>
        <UsageCode>{`9to5 pack hello.9t5 --png
9to5 run hello.png`}</UsageCode>
        <p className={styles.sectionLead}>
          Embed a schedule hosted at your own URL. Its server must allow cross-origin requests:
        </p>
        <UsageCode>{`<iframe
  src="${websiteBase}/embed/player/?src=https%3A%2F%2Fexample.com%2Fmy-schedule.9t5"
  title="My 9to5 schedule"
  width="100%"
  height="480"
  loading="lazy"
  style="border: 0"
></iframe>`}</UsageCode>
      </section>

      <section
        className={styles.documentation}
        id="docs"
        aria-label="Learn"
      >
        <h2>Learn</h2>
        <p className={styles.featuresLead}>Guides and references to help you learn 9to5.</p>
        <div className={styles.downloadVariants}>
          <DownloadSection
            title="Docs"
            description="Language guide, syntax reference, and architecture decisions for learning how 9to5 works."
            action={{ label: 'Open docs', icon: <FileEarmarkTextFill className={styles.downloadIcon} aria-hidden />, href: `${base}/docs/` }}
          />
          <DownloadSection
            title="Instruction Set"
            description="Browse the instruction reference for opcodes, operand forms, and their bytecode encodings."
            action={{ label: 'Open instruction set', icon: <FileEarmarkTextFill className={styles.downloadIcon} aria-hidden />, href: `${base}/9to5_instruction_set.html` }}
          />
          <DownloadSection
            title="Discord"
            description="Join the 9to5 community to share programs, ask questions, and follow updates."
            action={{ label: 'Join Discord', icon: <Discord className={styles.downloadIcon} aria-hidden />, href: 'https://discord.gg/8UdeCE74ug', external: true }}
          />
          <DownloadSection
            title="GitHub"
            description="Explore the source code, track development, and contribute to the 9to5 project."
            action={{ label: 'Open repository', icon: <Github className={styles.downloadIcon} aria-hidden />, href: 'https://github.com/Nauja/9to5', external: true }}
          />
        </div>
      </section>

      <footer className={styles.siteFooter}>
        <p>
          Site built <time dateTime={builtAt}>{formatBuildTime(builtAt)}</time>
        </p>
      </footer>
    </main>
  );
}

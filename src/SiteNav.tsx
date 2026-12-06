import { Nav, Navbar } from 'react-bootstrap';
import { Discord, Github } from 'react-bootstrap-icons';
import styles from '../styles/Home.module.css';

export function SiteNav({ page }: { page: 'home' | 'news' }) {
  const base = process.env.NEXT_PUBLIC_BASE_PATH ?? '';
  const homeSection = (section: string) =>
    page === 'home' ? `#${section}` : `${base}/#${section}`;

  return (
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
          <Nav.Link href={homeSection('language')}>Features</Nav.Link>
          <Nav.Link href={homeSection('download')}>Download</Nav.Link>
          <Nav.Link href={homeSection('usage')}>Usage</Nav.Link>
          <Nav.Link href={homeSection('news')}>News</Nav.Link>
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
  );
}

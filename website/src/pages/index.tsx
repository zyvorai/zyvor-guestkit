// Copyright 2026 Zyvor AI Labs · https://zyvor.dev
// SPDX-License-Identifier: LicenseRef-Zyvor-Production-2.0

import type {ReactNode} from 'react';
import Link from '@docusaurus/Link';
import useBaseUrl from '@docusaurus/useBaseUrl';
import Layout from '@theme/Layout';
import Heading from '@theme/Heading';
import Reveal from '@site/src/components/Reveal';

import styles from './index.module.css';

function Shot({file, alt, tall}: {file: string; alt: string; tall?: boolean}) {
  const src = useBaseUrl(`/${file}`);
  return (
    <figure className={tall ? `${styles.frame} ${styles.frameTall}` : styles.frame}>
      <div className={styles.chrome} aria-hidden="true">
        <i /><i /><i />
      </div>
      <img src={src} alt={alt} loading="lazy" />
    </figure>
  );
}

function Hero() {
  return (
    <header className={styles.hero}>
      <p className={styles.eyebrow}>GuestKit</p>
      <Heading as="h1" className={styles.heroTitle}>
        Know it will boot.
        <br />
        <span className={styles.grad}>Before you power it on.</span>
      </Heading>
      <p className={styles.heroSub}>
        Offline VM intelligence and migration assurance. GuestKit reads the
        disk while the guest is off, scores first-boot readiness from 0 to
        100, repairs it through a plan you can read, and certifies cutover
        with a signed Passport.
      </p>
      <div className={styles.cta}>
        <Link className={styles.primary} to="/docs/user-guides/getting-started">
          Get started
        </Link>
        <a className={styles.link} href="#console">
          See the console ›
        </a>
      </div>
      <Shot file="console-04-doctor.jpg" alt="GuestKit console: a boot score of 74 with ranked findings and a fix for each" tall />
    </header>
  );
}

const STATS: [string, string][] = [
  ['6', 'disk formats'],
  ['0–100', 'boot score'],
  ['0', 'appliance daemons'],
  ['8', 'migration targets'],
];

function Stats() {
  return (
    <section className={styles.stats}>
      {STATS.map(([n, l]) => (
        <div key={l}>
          <div className={styles.statN}>{n}</div>
          <div className={styles.statL}>{l}</div>
        </div>
      ))}
    </section>
  );
}

type Feature = {id?: string; kicker: string; title: string; body: string; file: string; alt: string; flip?: boolean};

const FEATURES: Feature[] = [
  {
    id: 'console',
    kicker: 'Doctor',
    title: 'A score, and the reason for it.',
    body: 'Every blocker comes with the evidence behind it and the fix. Pick a target such as KVM, Proxmox or KubeVirt and the same disk is scored for that platform.',
    file: 'console-04-doctor.jpg',
    alt: 'Doctor tab with a score of 74 and three findings',
  },
  {
    kicker: 'Plan and repair',
    title: 'Repairs you can read first.',
    body: 'Nothing is changed implicitly. Preview the repair, review each operation, then apply it with backups and rollback.',
    file: 'console-06-repair.jpg',
    alt: 'Repair preview listing the operations that would run',
    flip: true,
  },
  {
    kicker: 'Passport',
    title: 'Proof for the cutover window.',
    body: 'A signed Cutover Passport records what was checked, for which target, with what result. Compare two disks to see exactly what changed.',
    file: 'console-07-passport.jpg',
    alt: 'Passport tab with verdict and score',
  },
  {
    kicker: 'Cluster',
    title: 'Every VM in the cluster.',
    body: 'KubeVirt and Kairon machines in one list, with node, address and whether the guest agent is talking.',
    file: 'console-08-cluster.jpg',
    alt: 'Cluster page listing KubeVirt and Kairon VMs with a Platform column',
    flip: true,
  },
];

function Features() {
  return (
    <>
      {FEATURES.map((f) => (
        <section key={f.kicker} id={f.id} className={styles.feature}>
          <Reveal className={styles.copy}>
            <p className={styles.eyebrow}>{f.kicker}</p>
            <Heading as="h2" className={styles.h2}>{f.title}</Heading>
            <p className={styles.body}>{f.body}</p>
          </Reveal>
          <Reveal className={styles.shot}>
            <Shot file={f.file} alt={f.alt} />
          </Reveal>
        </section>
      ))}
    </>
  );
}

const CARDS: [string, string][] = [
  ['Offline by design', 'qcow2, VMDK, VHDX, VHD, VDI and raw, read through a pure-Rust engine over NBD or a loop mount. No appliance daemon, no power-on.'],
  ['Image audit', 'Hardening, boot, identity, network, cloud-init and multi-disk checks, with SARIF output, waivers and baselines for CI.'],
  ['In-guest agent', 'Health, exec, freeze, SSH keys and passwords over the QEMU guest-agent channel, with an admin switch for account changes.'],
  ['Everywhere you work', 'CLI, TUI, Python, web console, MCP server for AI tools, and a GitHub Action.'],
];

function Cards() {
  return (
    <section className={styles.cards}>
      <Heading as="h2" className={styles.h2c}>Built for the whole migration.</Heading>
      <div className={styles.grid}>
        {CARDS.map(([t, b]) => (
          <Reveal key={t} className={styles.card}>
            <h3>{t}</h3>
            <p>{b}</p>
          </Reveal>
        ))}
      </div>
    </section>
  );
}

function Suite() {
  return (
    <section className={styles.suite}>
      <p className={styles.eyebrow}>The Zyvor stack</p>
      <Heading as="h2" className={styles.h2c}>Export. Convert. Assure. Operate.</Heading>
      <p className={styles.suiteBody}>
        Export with Transiva, convert and deploy with h2kvm, assure with
        GuestKit, then operate on Zorvia or Zeus OS. FluxVM runs and manages the
        VMs.
      </p>
    </section>
  );
}

function Closer() {
  return (
    <section className={styles.closer}>
      <Heading as="h2" className={styles.closerTitle}>Know every disk will boot before cutover weekend.</Heading>
      <div className={styles.cta}>
        <Link className={styles.primary} to="https://zyvor.dev/schedule?utm_source=github&utm_medium=guestkit&utm_campaign=pages">
          Book a demo
        </Link>
        <Link className={styles.link} to="/docs/enterprise-trial-install">30-day Enterprise trial ›</Link>
      </div>
      <p className={styles.fine}>
        Source-available under the Zyvor Production Licence v2.0.
      </p>
    </section>
  );
}

export default function Home(): ReactNode {
  return (
    <Layout
      title="GuestKit: know it will boot"
      description="Offline VM intelligence and migration assurance. Score boot readiness before power-on, repair disks offline, certify cutover with a signed Passport.">
      <div className={styles.page}>
        <Hero />
        <Stats />
        <Features />
        <Cards />
        <Suite />
        <Closer />
      </div>
    </Layout>
  );
}

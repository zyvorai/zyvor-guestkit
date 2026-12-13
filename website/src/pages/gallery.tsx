// Copyright 2026 Zyvor AI Labs · https://zyvor.dev
// SPDX-License-Identifier: LicenseRef-Zyvor-Production-2.0

import type {ReactNode} from 'react';
import Layout from '@theme/Layout';
import Heading from '@theme/Heading';
import useBaseUrl from '@docusaurus/useBaseUrl';
import styles from './gallery.module.css';

type Shot = {
  src: string;
  caption: string;
};

type Video = {
  href: string;
  thumb: string;
  title: string;
  blurb: string;
};

// Captured from console/ (dark theme) running against the sample data in
// console/dev/mock-api.mjs. Sample data, not a live deployment.
const CONSOLE: Shot[] = [
  {src: '/console-01-overview.jpg', caption: 'Overview: disks in the vault, platform health, recent machines'},
  {src: '/console-02-machines.jpg', caption: 'Machines: every disk in the vault'},
  {src: '/console-03-inspect.jpg', caption: 'Inspect: OS identity and inventory'},
  {src: '/console-04-doctor.jpg', caption: 'Doctor: a boot score with ranked findings and a fix for each'},
  {src: '/console-05-plan.jpg', caption: 'Plan: the changes a migration needs'},
  {src: '/console-06-repair.jpg', caption: 'Repair: preview every operation before anything is applied'},
  {src: '/console-07-passport.jpg', caption: 'Passport: the signed record of what was checked'},
  {src: '/console-08-cluster.jpg', caption: 'Cluster: KubeVirt and Kairon VMs with a Platform column'},
  {src: '/console-09-compare.jpg', caption: 'Compare: what changed between two disks'},
];

// Recorded live against real deployments.
const VIDEOS: Video[] = [
  {
    href: 'https://www.youtube.com/watch?v=lLEBQoFceIs',
    thumb: 'https://i.ytimg.com/vi/lLEBQoFceIs/maxresdefault.jpg',
    title: '▶ CLI & TUI',
    blurb: 'Offline VM intelligence, explained',
  },
  {
    href: 'https://www.youtube.com/watch?v=usQX2rQIFM8',
    thumb: 'https://i.ytimg.com/vi/usQX2rQIFM8/maxresdefault.jpg',
    title: '▶ Web Dashboard — Overview',
    blurb: 'Server Image Vault, live KubeVirt cluster',
  },
  {
    href: 'https://www.youtube.com/watch?v=icTLVko588A',
    thumb: 'https://i.ytimg.com/vi/icTLVko588A/maxresdefault.jpg',
    title: '▶ Web Dashboard — Deep Dive',
    blurb: 'Sources, live cluster, one-click intelligence',
  },
  {
    href: 'https://www.youtube.com/watch?v=LYoqOye3P3I',
    thumb: '/machina-guestkit-demo-thumb.jpg',
    title: '▶ Machina × GuestKit',
    blurb: 'Live Linux guest agent — health, TRIM, netplan, services',
  },
];

function ShotCard({shot}: {shot: Shot}) {
  const src = useBaseUrl(shot.src);
  return (
    <figure className={styles.shot}>
      <img src={src} alt={shot.caption} loading="lazy" />
      <figcaption>{shot.caption}</figcaption>
    </figure>
  );
}

function VideoCard({video}: {video: Video}) {
  const local = useBaseUrl(video.thumb);
  const thumb = video.thumb.startsWith('/') ? local : video.thumb;
  return (
    <a className={styles.video} href={video.href} target="_blank" rel="noreferrer">
      <img src={thumb} alt={video.title} loading="lazy" />
      <strong>{video.title}</strong>
      <span>{video.blurb}</span>
    </a>
  );
}

export default function Gallery(): ReactNode {
  return (
    <Layout
      title="Gallery"
      description="The GuestKit web console and recorded demos of the CLI, TUI, dashboard and guest agent.">
      <header className={styles.header}>
        <div className="container">
          <Heading as="h1">Product tour</Heading>
          <p>
            The web console below is the bundled source-available UI rendering its offline
            demo data. The recorded demos further down were captured live
            against real deployments.
          </p>
        </div>
      </header>
      <main className="container">
        <div className={styles.grid}>
          {CONSOLE.map((shot) => (
            <ShotCard key={shot.src} shot={shot} />
          ))}
        </div>
        <Heading as="h2" className={styles.sectionTitle}>
          Recorded demos
        </Heading>
        <p className={styles.caption} style={{textAlign: 'center', marginBottom: '1.5rem'}}>
          CLI, TUI, the web dashboard on a KubeVirt cluster, and the guest agent.
        </p>
        <div className={styles.videos}>
          {VIDEOS.map((v) => (
            <VideoCard key={v.href} video={v} />
          ))}
        </div>
      </main>
    </Layout>
  );
}

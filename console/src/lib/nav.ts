// Single source of truth for navigation: the glass bar, the mobile sheet, hash routes and the
// command palette all read NAV. Only pages that work are listed.

export type Tone = 'indigo' | 'blue' | 'teal' | 'amber';

export interface NavItem {
  id: string;
  label: string;
  blurb: string;
}
export interface NavGroup {
  group: string;
  tone: Tone;
  items: NavItem[];
}

export const NAV: NavGroup[] = [
  { group: 'Overview', tone: 'indigo', items: [{ id: 'overview', label: 'Overview', blurb: 'Is the platform healthy, and what is in the vault' }] },
  {
    group: 'Machines',
    tone: 'blue',
    items: [
      { id: 'machines', label: 'Machines', blurb: 'Disks in the vault: inspect, doctor, passport and plan' },
      { id: 'compare', label: 'Compare', blurb: 'What changed between two disks' },
      { id: 'import', label: 'Import', blurb: 'Bring a disk in from a file or a URL' },
    ],
  },
  {
    group: 'Cluster',
    tone: 'teal',
    items: [
      { id: 'kubevirt', label: 'Cluster VMs', blurb: 'KubeVirt and Kairon VMs in the connected cluster' },
      { id: 'vmtools', label: 'VM tools', blurb: 'Guest agent coverage and the install bundle' },
    ],
  },
];

export const PAGES = NAV.flatMap((g) => g.items.map((i) => i.id));

export function groupOf(page: string): NavGroup | undefined {
  return NAV.find((g) => g.items.some((i) => i.id === page));
}

export function itemOf(page: string): NavItem | undefined {
  return NAV.flatMap((g) => g.items).find((i) => i.id === page);
}

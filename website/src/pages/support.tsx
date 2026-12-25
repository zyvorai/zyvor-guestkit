// Copyright 2026 Zyvor AI Labs · https://zyvor.dev
// SPDX-License-Identifier: LicenseRef-Zyvor-Production-2.0

import type {ReactNode} from 'react';
import Layout from '@theme/Layout';
import Heading from '@theme/Heading';
import styles from './support.module.css';

export default function Support(): ReactNode {
  return (
    <Layout
      title="Support GuestKit"
      description="Support GuestKit with a voluntary donation of any amount.">
      <header className="zv-page-header">
        <Heading as="h1">Support the project</Heading>
        <p>A donation of any amount is voluntary and supports development and maintenance.</p>
      </header>
      <main className={styles.body}>
        <p>
          Under the Free Use Addendum, evaluation is free for 60 days on any number of nodes (no production
          use), and use on up to 3 nodes for your own internal operations, production included, is free; beyond that a
          paid Order is needed. If it helps you, you can donate any amount you like. A donation is voluntary and
          supports development and maintenance. It is not a purchase: it buys no support, SLA,
          features, priority or license, and it is not tax-deductible (Zyvor AI Labs Private Limited
          is a company, not a charity).
        </p>
        <p className={styles.cta}>
          <a
            className="button button--primary button--lg"
            href="https://rzp.io/rzp/utwdYh3"
            target="_blank"
            rel="noopener noreferrer">
            Donate any amount
          </a>
        </p>
        <p>The page asks, optionally, which project the donation is for.</p>

        <h2>Looking for enterprise support?</h2>
        <p>
          Zyvor Enterprise (supported releases, SLAs, a named contact and enterprise features) is
          separate: <a href="mailto:sales@zyvor.dev">sales@zyvor.dev</a>.
        </p>
        <p>
          Use needs a paid Order beyond the free grants of the Free Use Addendum under the Zyvor Production Licence v2.0. Paid support is the one
          Zyvor Support meter, per node per year and never stacked per product: Supported INR 59,999
          incl. 18% GST in India / USD 600 excl. tax elsewhere (minimum 5 nodes: INR 299,995 / USD
          3,000); Supported Plus INR 119,999 / USD 1,200 (minimum INR 599,995 / USD 6,000). Prices:
          INR incl. 18% GST in India; US dollars excl. tax elsewhere (VAT, GST or sales tax added
          where applicable). Pay online by UPI, card or netbanking where a buy page exists;
          international cards work (charged in rupees); or request a US-dollar invoice by bank
          transfer. Buy / get a quote: <a href="https://zyvor.dev/buy">zyvor.dev/buy</a>. Custom
          pricing: contact <a href="mailto:sales@zyvor.dev">sales@zyvor.dev</a>.
        </p>
      </main>
    </Layout>
  );
}

<p align="center">
  <img src="src-tauri/icons/128x128.png" width="88" height="88" alt="" />
</p>

<h1 align="center">Gintee</h1>

<p align="center"><strong>GST billing, inventory and bookkeeping for Indian businesses.</strong></p>

<p align="center">
  <a href="https://rootmantle.tech">Product website</a> ·
  <a href="#run-locally">Run locally</a> ·
  <a href="documentation/README.md">Read the docs</a>
</p>

Gintee runs on your desktop, even when the internet goes down. Scan a sale, split the payment between cash and UPI, and print a receipt. At closing time, check what sold, what needs restocking and what customers still owe.

**Your records stay local.** The Free edition keeps up to three businesses in separate workspaces on one device. Open one workspace at a time, with its own accounts, stock and books.

## Project activity

[![CI on main](https://github.com/sajal-01/billify/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/sajal-01/billify/actions/workflows/ci.yml)
[![GitHub stars](https://img.shields.io/github/stars/sajal-01/billify?style=flat&logo=github)](https://github.com/sajal-01/billify/stargazers)
[![License options](https://img.shields.io/badge/license-AGPLv3%20%2F%20commercial-345044)](#license-and-security)
· [Browse releases](https://github.com/sajal-01/billify/releases)

## A day with Gintee

| When you need to… | In Gintee |
| --- | --- |
| Receive a delivery | Record the supplier bill, assign stock to a location and track batches, expiry dates or serial numbers. |
| Give a customer a price | Prepare a quotation and convert it to an invoice draft. Review the totals before you issue it. |
| Keep the queue moving | Hold a cart, scan the next order and take cash, card, UPI or bank payments. Print a thermal receipt or an A4 or A5 invoice. |
| Handle a return | Link a credit note to the original sale so you can trace the adjustment. |
| Close the day | Match payments to invoices, reconcile a bank statement and review margins by item, customer or bill. |

### Prepare for GST filing

Run GSTR-1 checks, export section CSVs and review the GSTR-3B working reports. Match purchases against imported records and check duplicates before sharing the reconciliation with your accountant.

Gintee also prepares [e-invoice and e-way bill files](documentation/EINVOICE.md). **You or your tax professional submit the files and file returns on the relevant portal.**

### Protect your records

Assign roles, set approvals and review the audit log. Keep a separate copy of your [business backups](documentation/DATA_SAFETY.md). Your recovery file restores account access only.

## Run locally

Install Node.js 24, npm and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your platform. From the repository root:

```sh
npm ci
npm run tauri dev
```

On first launch, choose **Create new account**, save the recovery-code file, and complete business setup. Existing accounts must save their own recovery file before opening the workspace after upgrading. **Remember me** keeps you signed in locally for up to 30 days.

To create another Free workspace, sign out and choose **Create new account**, then **Create a new workspace**. Gintee reopens into the new workspace (reopen it manually on mobile), where you can sign up. Use **Switch** on the auth screens to change workspaces, then sign in again.

If you forget your username or password, select the correct workspace and choose **Recovery** on the sign-in screen and paste the complete line from the recovery file. Keep the file private: it can reset your local credentials and remains valid after a reset. It is not a backup of your business data. To move business data to another installation, register an owner there and follow [Data & Backup](documentation/DATA_SAFETY.md).

### Development checks

Run the frontend and Rust checks before submitting changes:

```sh
npm run typecheck
npm run lint
npm test
npm run build
cd src-tauri
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

## Documentation

- [Product overview](documentation/PRODUCT_OVERVIEW.md) and [release status](documentation/RELEASE_STATUS.md)
- [Document types](documentation/DOCUMENTS.md) and [reports](documentation/REPORTS.md)
- [Documentation index](documentation/README.md), including data protection, compatibility, and support

## License and security

Gintee is available under the [GNU AGPL v3.0](LICENSE), with the additional terms in [NOTICE](NOTICE), or under a separate [commercial agreement](documentation/COMMERCIAL-AGREEMENT.md). See the [distribution terms](documentation/DISTRIBUTION_TERMS.md) for details.

For vulnerability reporting and desktop security, see [Security](SECURITY.md).

## Important Disclaimer

This information does not constitute professional advice or a formal recommendation. We recommend consulting a qualified tax professional before acting on it.

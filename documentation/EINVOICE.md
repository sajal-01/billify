# GST e-invoice and e-way bill files

Gintee prepares offline files for supported e-invoice and e-way bill workflows. It does not register an Invoice Reference Number (IRN), generate an e-way bill on the portal, or submit a GST return.

| Capability | Product behavior |
| --- | --- |
| E-invoice export | Prepares a portal file from an eligible issued document. Missing or invalid required fields can block the export. |
| E-way bill export | Prepares an offline file for supported goods movements. Availability depends on the document and transport information recorded. |
| IRN response import | Records a supported signed IRP response against the matching document and makes the recorded IRN and QR information available for printing. |
| Pending IRNs | Lists eligible documents without a recorded IRN. A pending entry does not indicate portal acceptance. |
| Reverse-charge self-invoice | Supports eligible recipient-generated self-invoices. Offline file availability and portal compatibility depend on the transaction type and applicable format. |

Exports are preparation records, not proof of registration or filing. The applicable portal determines acceptance. Gintee does not determine whether a taxpayer or transaction falls under a GST mandate.

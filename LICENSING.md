# Licensing Tradoor Terminal

Tradoor Terminal (tradoor) is open source under the [GNU Affero General Public License, version 3](LICENSE), AGPL-3.0, with one added term: [keep the credit](#keep-the-credit).

Copyright © 2026 rsalianto. Contributions belong to those who wrote them.

**In short:** you may make your own version, on two conditions: its source stays open under the AGPL-3.0, and it credits Tradoor Terminal. A closed or private version that you sell, hand out or host for others needs the owner's permission first: the [Business License](#business-license).

Open source does not mean free of conditions. The code is copyrighted, and whoever breaks these terms loses the right to use it.

This page explains the license in plain words. Apart from the added term, it changes nothing in it, and where the two differ, [LICENSE](LICENSE) decides.

## What you may do

| You want to | Under the AGPL-3.0 | What it asks of you |
|---|---|---|
| Run tradoor as it is | Yes | Nothing |
| Change it for yourself alone | Yes | Nothing: you need not publish it |
| Publish your own version or fork | Yes | Source under the AGPL-3.0, the credit, and a note that you changed it and when |
| Host a changed version for others | Yes | The same, with its complete source offered to everyone who uses it |
| Sell it, or charge for hosting it | Only with its source open | The same: buyers and users get the complete source and all the rights of the AGPL-3.0 |
| Sell, hand out or host a changed version with its source kept private | **No** | A [Business License](#business-license), before you do it |
| Take out the copyright, the license or the credit | **No** | |

- A port to another language, or a part copied into another project, is a version of tradoor too. So is one an AI tool wrote from this code.
- A separate application that only talks to tradoor through its API does not have to be open source for that alone.
- Breaking these terms ends your right to use the code under the AGPL-3.0 (section 8), and the copyright holder can have the copies taken down.

## Keep the credit

An additional term under section 7(b) of the AGPL-3.0, for all material by rsalianto in this repository. Every copy or changed version that you share, or let others use over a network, must keep this attribution:

> Tradoor Terminal © 2026 rsalianto, https://github.com/tradoor-terminal/tradoor

Keep it in both places:

1. the README, or the documentation that takes its place;
2. the legal notice its interface shows, which in tradoor is under **License** in Help.

A changed version may add its own name and copyright beside it, for example "MyTerminal, based on Tradoor Terminal © 2026 rsalianto", with the link.

## What the owner asks of you

Requests, not conditions of the AGPL-3.0:

- **Leave the exchange referral links and partner codes as they are.** They cost your users nothing extra, and they are part of what pays for tradoor's servers, data and development. Swapping them for your own takes that income from the project you are building on, and from the updates you would get from it.
- **Talk to the owner before you sell a version**, also when its source is open.

## Business License

For a company that wants to keep its changes private. It is offered by the owner, rsalianto, through [GitHub Sponsors](https://github.com/sponsors/rsalianto), where the current price is.

Use, modify, and deploy Tradoor Terminal commercially without disclosing your modifications under the AGPL-3.0. It covers one company and its employees while the sponsorship is active.

Also included:

- Company logo in Tradoor Terminal's GitHub README, linked to your website.
- Ongoing updates and bug fixes.
- Direct email support.

Signed license terms are sent by email after sponsoring. Those signed terms are the license: this page alone does not grant it.

**Without a commercial license**, Tradoor Terminal follows the AGPL-3.0. Modifications distributed or made available over a network must comply with its source disclosure requirements. Independent applications interacting through APIs are not automatically required to be open source.

## Code from others

The Lighter signer (`crates/trade/src/lighter`) is ported from Lighter's own Go library, which is under Apache-2.0. The libraries tradoor builds on keep their own licenses.

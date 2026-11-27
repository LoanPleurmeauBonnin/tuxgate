# Research and feasibility study: Riot Vanguard on Linux

Status of this document: research snapshot, **28 November 2026**.
This project is independent. It is not affiliated with, endorsed by, or sponsored by Riot Games, CachyOS, Epic Games, Valve or Microsoft.

## 1. Verdict in one page

**Riot Vanguard does not run on Linux, and nothing this project can build will change that.**

- Riot has published no Linux build of Vanguard and has announced no plan for one. Its only published position on Linux (April 2024) is a refusal, and no later official statement was found. [S1]
- Vanguard's protection depends on a Windows kernel-mode driver and on Windows platform security features (TPM 2.0, Secure Boot, HVCI/VBS, IOMMU). [S2] [S3] [S4]
- Wine and Proton do not support kernel-space anti-cheat. Valve says so in its own partner documentation. [S7]
- Riot explicitly refuses virtual machines. [S5]
- Any technique that would make the games start anyway (spoofing the environment, hiding a VM, emulating the driver, patching Riot's files) is a circumvention of an anti-cheat. This project will not implement, document or link to such techniques.

What has changed since 2024, and matters for the future:

- On 14 October 2026 Epic announced **Easy Anti-Cheat Linux v2**, an anti-cheat for Linux built on attested boot: Secure Boot, a kernel signed by a key the vendor trusts, TPM 2.0 measured boot, kernel lockdown, signed modules only, IOMMU. [S9] [S10]
- CachyOS shipped a dedicated signed kernel (`linux-cachyos-eac`) and tooling for it in November 2026. [S11]

In 2024 Riot's stated blocker was that Linux did not let it "attest boot state or kernel modules". [S1] A vendor-attested Linux boot chain now exists in production for another anti-cheat. That removes part of the technical argument. It does **not** mean Vanguard will follow: the decision, the server-side verification and the client all belong to Riot.

**What this project can honestly deliver:** system diagnostics, a sourced compatibility database, help with dual boot, local reports, and a maintained record of the facts. That is the scope of Tuxgate.

## 2. Method and reliability scale

Sources were read on 28 November 2026. Each claim below cites a source from the register in section 3.

| Grade | Meaning |
|---|---|
| **A** | Primary source (the vendor's or project's own page), read directly for this study |
| **A-** | Primary source that exists but could not be read directly (login wall or bot protection); content known through search excerpts or secondary coverage |
| **B** | Reputable secondary source (established press, Wikipedia) |
| **C** | Community source, individual project, or commercial blog; treat as a lead, not a fact |

A statement marked *(background)* comes from general engineering knowledge and was not re-verified against a source for this study.

A theoretical possibility is never presented as a working feature. Where something is unknown, this document says "unknown".

## 3. Source register

| ID | Source | Date | Grade | Used for |
|---|---|---|---|---|
| S1 | Riot Games, "/dev: Vanguard x LoL", by mirageofpenguins — leagueoflegends.com/en-us/news/dev/dev-vanguard-x-lol/ | 2024-04-11 | A | Riot's position on Linux, VMs, macOS; boot-time loading; TPM 2.0 |
| S2 | Riot Games, "/dev/null: Anti-Cheat Kernel Driver" — leagueoflegends.com/en-us/news/dev/dev-null-anti-cheat-kernel-driver/ | 2020-02-03 | A | Why a kernel driver |
| S3 | Riot Support, "Vanguard Security Requirements" — support.riotgames.com/en-us/riot/performance/vanguard-security-requirements | 2026-05-31 | A | TPM 2.0, Secure Boot, Memory Integrity (HVCI/VBS), IOMMU |
| S4 | Riot Support, "Vanguard Pre-Check" — support.riotgames.com/en-us/riot/support-tools/vanguard-pre-check | 2026-06-24 | A | On-demand mode and its requirements |
| S5 | Riot Support, error articles VAN 9100 and VAN 138 — support.riotgames.com/en-us/riot/client/error-van-9100 | undated, seen 2026-11 | A- | Virtual machines are refused |
| S6 | Riot Games, "Legal Jibber Jabber" — riotgames.com/en/legal | last updated 2018-08 | A | Use of Riot names and trademarks |
| S7 | Valve, Steamworks documentation, "Steam Hardware and Proton" — partner.steamgames.com/doc/steamdeck/proton | undated, seen 2026-11 | A | Proton anti-cheat support and its limits |
| S8 | GamingOnLinux, BattlEye and EAC opt-in coverage — gamingonlinux.com | 2021-09 / 2021-11 | B | History of the opt-in model |
| S9 | Epic Online Services, "Introducing Easy Anti-Cheat Linux v2" — onlineservices.epicgames.com/news/introducing-easy-anti-cheat-linux-v2 | 2026-10-14 | A- | EAC Linux v2 design (page redirects to a login; known via excerpts and S10) |
| S10 | Press coverage of EAC Linux v2: Tom's Hardware, VideoCardz, Hardware Busters, Igor's Lab | 2026-10 / 2026-11 | B | EAC Linux v2 requirements, Steam Deck status |
| S11 | CachyOS wiki, "Easy Anti-Cheat (Linux v2)" — wiki.cachyos.org/configuration/easy_anti_cheat/ | 2026-11 | A | Concrete attested-boot setup on CachyOS |
| S12 | CachyOS wiki, "Secure Boot Setup" — wiki.cachyos.org/configuration/secure_boot_setup/ | 2026-11-10 | A | `sbctl`, boot managers, signing |
| S13 | CachyOS wiki, "Boot Managers" — wiki.cachyos.org/installation/boot_managers/ | 2025-12-21 | A | systemd-boot, Limine, rEFInd, GRUB; Windows detection |
| S14 | CachyOS wiki, "Kernel" — wiki.cachyos.org/features/kernel/ | 2026-08-31 | A | Kernel variants |
| S15 | CachyOS wiki, "Gaming" — wiki.cachyos.org/configuration/gaming/ | 2026-07-26 | A | `proton-cachyos`, `wine-cachyos`, gaming meta-packages |
| S16 | Linux kernel documentation, "Kernel module signing facility" — docs.kernel.org/admin-guide/module-signing.html | current | A | `CONFIG_MODULE_SIG`, `module.sig_enforce` |
| S17 | Linux man-pages, `kernel_lockdown(7)` — man7.org | man-pages 6.19 | A | Lockdown |
| S18 | Linux kernel documentation, efivarfs — docs.kernel.org/filesystems/efivarfs.html | current | A | EFI variable file format |
| S19 | Linux kernel ABI, `sysfs-class-tpm` — kernel.org/doc/Documentation/ABI/stable/sysfs-class-tpm | current | A | `tpm_version_major`, PCR files |
| S20 | Linux IMA wiki — sourceforge.net/p/linux-ima/wiki/Home/ | old (2.6–3.x era) | A | IMA measurement and attestation concepts |
| S21 | Microsoft Learn, "Virtualization-based Security (VBS)" | updated 2025-09-04 | A | VBS and its hardware requirements |
| S22 | Microsoft Learn, "Enable memory integrity" | updated 2026-11-17 | A | HVCI |
| S23 | Microsoft Learn, "Driver Signing Policy" | updated 2025-07-18 | A | Who may sign a Windows kernel driver |
| S24 | Microsoft Learn, "Secure the Windows boot process" | updated 2026-11-17 | A | Secure Boot, Trusted Boot, ELAM, Measured Boot, remote attestation |
| S25 | systemd manuals, `systemctl(1)` and `bootctl(1)` — freedesktop.org, systemd 262 | current | A | `--boot-loader-entry=`, `bootctl list --json` |
| S26 | Arch Linux manual, `PKGBUILD(5)` — man.archlinux.org, pacman 7.1.0 | 2026-10-24 | A | Packaging fields |
| S27 | Arch Wiki: Rust package guidelines, AUR submission guidelines, Pacman/Package signing | n/a | A- | Packaging conventions (wiki blocks automated readers; not re-read) |
| S28 | Are We Anti-Cheat Yet — areweanticheatyet.com | VALORANT entry dated 2024-01-26 | C | VALORANT listed "Denied" |
| S29 | GamingOnLinux anti-cheat database, 2XKO entry | 2026-07-15 | B | 2XKO uses Vanguard, "Broken" |
| S30 | League of Linux — leagueoflinux.org | archived mid-2024, LoR page maintained | C | Community status per game |
| S31 | Maksim-Nikolaev/lor-proton (GitHub) | 2026-10 or later | C | Legends of Runeterra regression report |
| S32 | s-uryansh/vanguard-linux-poc (GitHub) | 2026 | C | Third-party attestation proof of concept |
| S33 | KitGuru / Neowin, League of Legends leaving GeForce NOW | 2024 | B | Cloud gaming and Vanguard |
| S34 | Wikipedia, "Riot Vanguard" | seen 2026-11 | B | Vanguard On-Demand release date |
| S35 | Riot Support, "Vanguard Error Codes (2XKO)" — support-2xko.riotgames.com | undated, seen 2026-11 | A- | 2XKO uses Vanguard (title seen in search results; page not read) |

## 4. What Riot has published about Vanguard

- **A kernel-mode driver plus a client.** Riot explains that cheats increasingly run in the kernel, above user-mode anti-cheat, where they can tamper with the system calls an anti-cheat relies on. Its answer is its own kernel driver. [S2]
- **Purpose of the driver.** Not to collect more data, but to confirm that the game runs "in an environment we can trust". [S1]
- **Loaded at boot.** The driver loads at Windows startup so Riot can attest that nothing was tampered with between boot and game launch. It is also positioned early in boot to block known signed-but-vulnerable drivers. [S1]
- **TPM 2.0.** Required for League of Legends with Vanguard. Riot uses it for certificate validation and as a hardware identifier that is hard to forge, which supports hardware bans. [S1]
- **Current requirement list.** Riot's support page says Vanguard "may require certain Windows security features": TPM 2.0, Secure Boot, Memory Integrity (HVCI / VBS), IOMMU. [S3]
- **On-demand mode (June 2026).** An optional mode in which Vanguard starts with the game instead of with Windows. It is offered only on devices with Windows 11 25H2 or newer, Secure Boot, TPM 2.0, IOMMU, VBS and HVCI. [S4] [S34]
- **Virtual machines.** Refused. The support articles for VAN 9100 and VAN 138 tell the player to use a standard Windows PC. [S5] Riot's reasoning: a cheat could run on the host and inspect the guest where Vanguard cannot see it. [S1]

The trend from 2024 to 2026 is clear: Vanguard leans **more** on hardware-rooted Windows security, not less.

## 5. The nine questions

### Q1. Why does Vanguard not work on Linux?

Three independent reasons, any one of which is sufficient.

1. **There is no Linux Vanguard.** Riot ships a Windows kernel driver and a Windows client. No Linux component exists. [S1] [S3]
2. **Riot has declined to support Linux.** In April 2024 Riot wrote that it has never officially supported Linux, that Linux did not give it enough ability to attest boot state or kernel modules, that distribution differences compound the difficulty, and that with roughly 800 daily Linux players on League the risk was "not worth the payoff". [S1]
3. **Compatibility layers cannot carry it.** Wine and Proton do not run Windows kernel-space anti-cheat drivers. [S7]

### Q2. Which parts of the architecture depend on Windows?

| Part | Windows dependency | Source |
|---|---|---|
| Kernel driver | Written against the Windows kernel driver model; must be signed through Microsoft's Hardware Dev Center to load on Windows 10 1607+ | [S2] [S23] |
| Early-boot positioning | Relies on Windows boot ordering to load before other drivers | [S1] |
| Trust in the environment | Built on Secure Boot, Trusted Boot, Measured Boot and the TPM as Windows exposes them | [S24] |
| Memory integrity | HVCI moves kernel code-integrity decisions into the Windows hypervisor | [S21] [S22] |
| DMA protection | IOMMU as enforced by Windows VBS / Kernel DMA Protection | [S3] [S21] |
| Hardware identity | TPM 2.0 endorsement used as a ban anchor | [S1] |
| Client and game | Windows user-mode binaries | *(background)* |

The server side matters as much as the client: Riot's servers decide which environments are acceptable. Even a perfect client-side implementation by a third party would be an environment Riot's servers have no reason to trust.

### Q3. Which parts could legitimately be studied or replaced?

- **Studied:** everything Riot, Microsoft, Epic, Valve and the Linux kernel have published. That is what this document does.
- **Replaced:** nothing in Vanguard. Replacing or emulating any Vanguard component means presenting Riot's servers with something that claims to be Vanguard and is not. That is circumvention, whatever the intent.
- **Built independently:** tooling that measures the local machine and reports the result to its owner. It can tell a user whether their Linux system has the security properties an attestation-based anti-cheat would ask for. It cannot make any anti-cheat accept the machine.

### Q4. Which Linux interfaces could play an equivalent role?

These are the Linux counterparts of what Vanguard uses on Windows. This table describes equivalence of **function**, not a working substitute.

| Need | Windows | Linux counterpart | Source |
|---|---|---|---|
| Verified boot chain | Secure Boot + Trusted Boot | UEFI Secure Boot with a signed boot manager and signed kernel (`sbctl`, shim, signed UKIs) | [S12] [S24] |
| Boot measurement | Measured Boot into TPM PCRs | Boot manager and kernel measurements into TPM PCRs; `/sys/class/tpm/tpm0/pcr-sha256/N` | [S19] [S13] |
| Remote attestation | TPM-signed boot log sent to a server | TPM2 quote over PCRs plus event log; IMA measurement list in PCR 10 | [S20] [S24] |
| Kernel code integrity | HVCI | Kernel lockdown (integrity mode) plus enforced module signatures | [S16] [S17] |
| Only trusted kernel code | Microsoft-signed drivers only | `CONFIG_MODULE_SIG_FORCE` or `module.sig_enforce=1`; keys in `.builtin_trusted_keys` | [S16] |
| Runtime observation | Kernel driver callbacks | eBPF and BPF LSM, without a custom kernel module | [S9] [S10] |
| DMA protection | Kernel DMA Protection | IOMMU (`intel_iommu=on`, `iommu.passthrough=0`) | [S11] |
| Hardware identity | TPM endorsement key | TPM endorsement key (same hardware) | [S19] |

Two caveats on CachyOS specifically: systemd-boot and GRUB measure into TPM PCRs, while rEFInd and Limine do not pass the PCR0 reconstruction test according to the CachyOS wiki. [S13]

**The structural difference** is who holds the root of trust. On Windows, Microsoft signs the kernel and every driver. On Linux the machine owner can build and sign their own kernel. A lockdown flag that the owner can compile out proves nothing to a remote party. An anti-cheat therefore has to trust a *specific kernel binary signed by a specific party*, verified through the TPM, not merely "Secure Boot is on".

### Q5. Why are Wine and Proton not enough?

- Wine reimplements the Windows user-mode API. It does not provide a Windows kernel into which `vgk`-style drivers can load with real authority. *(background)*
- Valve's own documentation: Proton supports some anti-cheat middleware in user space (Easy Anti-Cheat, BattlEye), each requiring the game developer to opt in, and "Kernel-space solutions are not currently supported and are not recommended." [S7]
- The EAC and BattlEye support that exists under Proton is a cooperative arrangement: the anti-cheat vendor ships a Linux-side module and each game developer enables it. [S7] [S8] Riot is both vendor and developer for Vanguard and has done neither.
- Even if Wine could load the driver, the driver would be inspecting an emulated Windows, not the real kernel beneath it. That is exactly the blind spot Riot refuses in virtual machines. [S1]

### Q6. Why is virtualisation a problem?

- **Riot refuses it by policy.** VAN 9100 and VAN 138 are the errors a virtualised environment produces. [S5]
- **The reasoning is sound from Riot's side.** Code on the host can read and modify guest memory invisibly to anything inside the guest. [S1]
- **Getting past the check means hiding the hypervisor**, which is deceiving the anti-cheat. This project will never do that, and accounts used that way are exposed to bans.
- **Cloud gaming was affected too.** League of Legends was withdrawn from GeForce NOW in 2024 because Vanguard does not support virtual machines. [S33] Whether any Riot title is available on a cloud service today was not established by this study; check the service's own list.

### Q7. What would have to change on Riot's side?

All of the following, and only Riot can do any of them:

1. Decide to support Linux at all.
2. Ship a Linux client-side component (a native module, or a Proton-compatible one in the manner of EAC and BattlEye).
3. Define an attestation policy for Linux: which distributions' signing keys, which kernel configuration, which boot managers.
4. Accept those attestations on its servers.
5. Work with distributions so that signed kernels and boot chains are available, as Epic is doing. [S9] [S10]

### Q8. What can be built independently of Riot?

- A **diagnostic engine**: distribution, kernel, GPU and drivers, Vulkan, Wine, Proton, Secure Boot, TPM, IOMMU, lockdown, module signature enforcement, virtualisation, boot manager.
- A **readiness view** of the security properties that attestation-based anti-cheat requires on Linux, clearly labelled as local detection and not as any vendor's validation.
- A **compatibility database** of Riot titles with a status, a reason, a source and a date for each.
- A **dual-boot helper**: detect an existing Windows installation and, after explicit confirmation, reboot into it once.
- **Local, anonymisable reports** a user can share when asking for help.
- A **maintained factual record**, so the community stops rediscovering the same dead ends.

### Q9. What is the most realistic path forward?

1. **Today:** dual boot is the only way to play Vanguard-protected titles on a machine that otherwise runs Linux. Make that path safe and painless.
2. **Now and continuing:** make the facts easy to find and keep them current. Show users what their system looks like against the attested-boot model.
3. **If Riot moves:** the EAC Linux v2 model is the most plausible shape for Linux support, since it answers Riot's own 2024 objection. A user whose system already satisfies that model would be best placed. This project can track readiness; it cannot create support.
4. **Advocacy:** demand is a legitimate signal. Riot cited player numbers in its refusal. [S1] Petitions and feedback through official channels are the appropriate route.

## 6. The EAC Linux v2 precedent

What is established:

- Epic announced a rebuilt Linux anti-cheat on 14 October 2026, to be piloted with Fortnite. It drops the kernel module and relies on existing Linux security features together with eBPF. [S9] [S10]
- Requirements, as implemented on CachyOS: Secure Boot with a kernel signed by a key Epic trusts; TPM 2.0 measured boot (fTPM and PTT accepted); kernel lockdown in integrity mode; only signed modules; IOMMU on; kexec disabled; BPF LSM active. [S11]
- CachyOS kernel command line for this mode:
  `lockdown=integrity lsm=landlock,lockdown,yama,integrity,bpf iommu.passthrough=0 intel_iommu=on module.sig_enforce=1 sysctl.kernel.kexec_load_disabled=1` [S11]
- The kernel must be the distribution's signed build. CachyOS signs `linux-cachyos-eac` and its systemd-boot with the "CachyOS EAC CA"; re-signing them with the user's own key makes EAC stop recognising them. [S11] [S12]
- **Out-of-tree and DKMS modules do not load** in that boot entry. NVIDIA, ZFS and r8125 are shipped as prebuilt signed packages. [S11]
- Steam Deck is not supported yet. [S10] [S11]
- The design has drawn criticism from open-source advocates for restricting which kernels a player may run. [S10]

What this means for Riot titles:

- It shows that vendor-verified boot state on Linux is achievable in practice, and that a distribution can deliver it.
- It costs the user real freedom on that boot entry: no self-built kernel, no arbitrary modules.
- It is **not evidence that Riot will adopt the same approach**. Riot has said nothing on the subject since Epic's announcement that this study could find.

## 7. Related third-party work

- **vanguard-linux-poc** [S32]: an individual's proof of concept of an attestation path (eBPF monitors, TPM2 quote, Secure Boot check, a mock verifier), described by its author as proposed to Riot. Its README states that Valorant does not run on Linux and does not claim otherwise. It shows no licence in the content read, has a handful of commits, and is unrelated to Riot's servers. It is noted here as a design reference only; this project does not depend on it or reuse its code.
- **League of Linux** [S30]: the long-running community hub, largely archived since Vanguard reached League in 2024.

## 8. Riot titles: documented status

Statuses below are **documented from sources**, not tested by this project.

| Title | Anti-cheat | Status on Linux | Basis | Grade |
|---|---|---|---|---|
| VALORANT | Vanguard | Blocked | Vanguard required [S3]; listed "Denied" [S28] | A / C |
| League of Legends | Vanguard (since 2024) | Blocked | Riot's own statement [S1] | A |
| Teamfight Tactics (PC) | Vanguard, through the League client | Blocked on desktop | Shares the League client *(background)*; community hub marks it as limited [S30] | C |
| 2XKO | Vanguard | Blocked | Riot publishes Vanguard error codes for 2XKO [S35]; listed "Broken" [S29] | B |
| Legends of Runeterra | No Vanguard requirement found | Reported to run through Wine/Proton; a regression is reported since Riot Client v142 (October 2026) | Community reports only [S30] [S31] | C |
| Wild Rift | n/a | Not applicable (mobile title) | — | — |

Open points: whether Legends of Runeterra uses any anti-cheat was not confirmed from a primary source; the reported regression was not reproduced.

## 9. Naming and trademarks

Riot's "Legal Jibber Jabber" policy (last updated August 2018) states that without a written licence a project may not use Riot's logos or trademarks, may not register domain names or social accounts using Riot's names, and that Riot may require any project to stop at any time. It asks community projects to carry a notice that Riot does not endorse or sponsor them. [S6]

The policy is written for fan content that reuses Riot's game assets, and does not address a diagnostic tool that uses none. Referring to Riot's products by name in order to describe compatibility is ordinary descriptive use. Using "Riot" as the leading word of the project's own name is a different matter and is the form most likely to cause confusion with official software. This is not legal advice.

**Decision (28 November 2026):** the project was first drafted as "Riot Linux Companion" and renamed **Tuxgate** before any publication. Riot's names appear only descriptively, to say which games the tool is about.

Whatever the name, the project: uses no Riot logo or artwork, redistributes no Riot file, and states its independence prominently.

## 10. Classification

**Feasible today**

- Hardware and software diagnostics on Linux, without privileges.
- Reporting Secure Boot, TPM, IOMMU, lockdown and module-signing state as *local detections*.
- A sourced compatibility database and local test history.
- Detecting a Windows installation and rebooting into it once, with confirmation.
- Packaging for Arch and CachyOS.

**Can be explored without circumventing anything**

- A "readiness" view against the attested-boot model that EAC Linux v2 uses.
- Reading TPM PCR values and the boot event log for the owner's own information.
- Tracking official statements from Riot and other vendors.

**Requires Riot**

- Any Linux build of Vanguard or of a Vanguard-protected game.
- Any server-side acceptance of a Linux environment.
- Opt-in under Proton, in the way EAC and BattlEye games do it.

**Impossible or not demonstrated**

- Running the Vanguard Windows kernel driver on Linux, in Wine or in Proton.
- Playing Vanguard-protected titles in a virtual machine within Riot's rules.
- A third-party "compatible" Vanguard implementation: it could not be validated and would be a circumvention.

## 11. Limits of this study

- Epic's announcement [S9] and the Arch Wiki pages [S27] could not be read directly; they are graded A-.
- No Riot statement about Linux later than April 2024 was found. Absence of a statement is not a statement.
- Game statuses in section 8 were not tested. A status can change with any client update.
- Nothing here was verified on real CachyOS hardware by the author of this document.

## 12. Re-check list

Review these when updating this document: the Riot support pages [S3] [S4] [S5]; Riot's dev blog for any Linux statement; Epic's EAC Linux v2 rollout and the list of supported distributions; the CachyOS EAC guide [S11]; Valve's Proton anti-cheat documentation [S7].

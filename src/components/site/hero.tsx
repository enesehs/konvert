"use client";

import * as React from "react";
import Link from "next/link";
import { Check, Copy, Terminal, ExternalLink, ArrowRight, Github } from "lucide-react";
import { Container } from "./section";
import { ConvertDemo } from "./convert-demo";
import { Reveal } from "./reveal";
import { useI18n } from "@/lib/i18n";
import { useKonvertVersion } from "@/lib/version";
import { cn } from "@/lib/utils";

type QuickDistro = "script" | "arch";

function highlightManagers(text: string) {
  const parts = text.split(/(Dolphin|Nautilus|Nemo|Thunar)/g);
  return parts.map((part, i) => {
    if (["Dolphin", "Nautilus", "Nemo", "Thunar"].includes(part)) {
      return (
        <span
          key={i}
          className="font-semibold text-foreground"
        >
          {part}
        </span>
      );
    }
    return part;
  });
}

export function Hero() {
  const { t } = useI18n();
  const { version } = useKonvertVersion();
  const [copied, setCopied] = React.useState(false);
  const [distro, setDistro] = React.useState<QuickDistro>("arch");

  const distroTabs: Array<{ id: QuickDistro; label: string; cmd: string }> = [
    { id: "arch", label: "Arch / AUR", cmd: "yay -S konvert-bin" },
    { id: "script", label: "SHA-256 Script", cmd: t.hero.oneLinerCommand },
  ];

  const activeTab = distroTabs.find((tab) => tab.id === distro) ?? distroTabs[0];

  const copyCommand = async () => {
    const cmd = activeTab.cmd;
    let ok = false;
    try {
      await navigator.clipboard.writeText(cmd);
      ok = true;
    } catch {
      try {
        const ta = document.createElement("textarea");
        ta.value = cmd;
        ta.setAttribute("readonly", "");
        ta.style.position = "fixed";
        ta.style.opacity = "0";
        document.body.appendChild(ta);
        ta.select();
        ok = document.execCommand("copy");
        document.body.removeChild(ta);
      } catch {
        ok = false;
      }
    }
    if (ok) {
      setCopied(true);
      setTimeout(() => setCopied(false), 2000);
    }
  };

  return (
    <section className="relative overflow-x-clip border-b border-border bg-background pt-10 pb-16 sm:pt-14 sm:pb-20 lg:pt-16 lg:pb-24">
      <div className="dot-grid pointer-events-none absolute inset-0 opacity-40" aria-hidden="true" />

      <Container className="relative">
        <div className="grid grid-cols-1 items-center gap-10 lg:grid-cols-[minmax(0,0.88fr)_minmax(0,1.2fr)] lg:gap-12">
          <div>
            <Reveal>
              <div className="inline-flex items-center gap-2 rounded-[3px] border border-border bg-muted/70 px-3 py-1 font-mono text-[11px] text-foreground">
                <span className="h-1.5 w-1.5 rounded-full bg-brand" aria-hidden="true" />
                <h1 className="font-sans text-[11.5px] font-semibold tracking-wider text-foreground uppercase">
                  {t.hero.seoH1}
                </h1>
              </div>
            </Reveal>

            <Reveal delay={0.05}>
              <div
                aria-hidden="true"
                className="mt-5 font-heading font-heading-expanded text-[2.75rem] font-bold leading-[1.02] tracking-[-0.03em] sm:text-[3.4rem] lg:text-[3.85rem] text-foreground"
              >
                {t.hero.displayTitle1}
                <br />
                <span className="text-brand-strong">{t.hero.displayTitle2}</span>
              </div>
            </Reveal>

            <Reveal delay={0.1}>
              <p className="mt-5 max-w-[520px] text-[15.5px] sm:text-[16.5px] leading-[1.65] text-muted-foreground">
                {highlightManagers(t.hero.valueProposition)}
              </p>
            </Reveal>

            <Reveal delay={0.15}>
              <div className="mt-7 max-w-[520px]">
                <div className="flex flex-wrap items-center justify-between gap-2 pb-2">
                  <span className="flex items-center gap-1.5 font-mono text-[11px] font-semibold tracking-wider text-foreground uppercase">
                    <Terminal className="h-3.5 w-3.5 text-brand-strong" aria-hidden="true" />
                    <span>{t.hero.installBtn}</span>
                  </span>

                  <div
                    role="tablist"
                    aria-label="Quick install method"
                    className="inline-flex items-center gap-1 rounded-[4px] border border-border bg-muted/60 p-0.5"
                  >
                    {distroTabs.map((tab) => (
                      <button
                        key={tab.id}
                        type="button"
                        role="tab"
                        aria-selected={distro === tab.id}
                        onClick={() => {
                          setDistro(tab.id);
                          setCopied(false);
                        }}
                        className={cn(
                          "rounded-[3px] px-2.5 py-0.5 font-mono text-[10.5px] font-medium transition-colors cursor-pointer",
                          distro === tab.id
                            ? "bg-brand text-white shadow-2xs"
                            : "text-muted-foreground hover:text-foreground"
                        )}
                      >
                        {tab.label}
                      </button>
                    ))}
                    <a
                      href="https://github.com/enesehs/konvert/releases/latest"
                      target="_blank"
                      rel="noopener noreferrer"
                      className="inline-flex items-center gap-1 rounded-[3px] px-2 py-0.5 font-mono text-[10.5px] font-medium text-muted-foreground transition-colors hover:text-foreground"
                    >
                      <span>.deb / .rpm</span>
                      <ExternalLink className="h-2.5 w-2.5 opacity-70" aria-hidden="true" />
                    </a>
                  </div>
                </div>

                <div className="group relative flex items-center justify-between rounded-[4px] border border-border bg-slate-100 text-slate-900 dark:bg-[#0c121c] dark:text-[#e2e8f0] p-1.5 pl-3.5 font-mono text-[12.5px] shadow-xs transition-all focus-within:border-brand">
                  <div className="flex items-center gap-2.5 overflow-x-auto scroll-thin py-1">
                    <span className="select-none font-bold text-brand-strong">$</span>
                    <code className="whitespace-nowrap font-mono">{activeTab.cmd}</code>
                  </div>

                  <button
                    type="button"
                    onClick={copyCommand}
                    aria-label={copied ? t.hero.copied : t.hero.copy}
                    className="ml-3 inline-flex h-9 shrink-0 items-center gap-1.5 rounded-[3px] bg-brand text-white hover:bg-[#0369a1] px-4 font-sans text-[12.5px] font-semibold transition-colors cursor-pointer shadow-xs"
                  >
                    {copied ? (
                      <>
                        <Check className="h-3.5 w-3.5 text-emerald-300" aria-hidden="true" />
                        <span>{t.hero.copied}</span>
                      </>
                    ) : (
                      <>
                        <Copy className="h-3.5 w-3.5" aria-hidden="true" />
                        <span>{t.hero.copy}</span>
                      </>
                    )}
                  </button>
                </div>

                <div className="mt-2.5 flex items-center justify-between px-0.5 text-[12.5px] text-muted-foreground">
                  <Link
                    href="/#kurulum"
                    className="inline-flex items-center gap-1 font-medium text-muted-foreground hover:text-brand-strong transition-colors"
                  >
                    <span>{t.hero.allInstallOptions}</span>
                    <ArrowRight className="h-3.5 w-3.5" aria-hidden="true" />
                  </Link>

                  <a
                    href="https://github.com/enesehs/konvert"
                    target="_blank"
                    rel="noopener noreferrer"
                    className="inline-flex items-center gap-1 font-medium text-muted-foreground hover:text-foreground transition-colors"
                  >
                    <Github className="h-3.5 w-3.5" aria-hidden="true" />
                    <span>GitHub</span>
                    <ExternalLink className="h-3 w-3 opacity-70" aria-hidden="true" />
                  </a>
                </div>
              </div>
            </Reveal>

            <Reveal delay={0.2}>
              <div className="mt-8 max-w-[520px] border-t border-border pt-4">
                <div className="flex items-center justify-between font-mono text-[10.5px] font-semibold tracking-wider text-muted-foreground uppercase">
                  <span>{t.hero.supportedManagersTitle}</span>
                  <span>{version} · GPL-3.0</span>
                </div>

                <div className="mt-2.5 grid grid-cols-2 gap-2 font-sans text-[12.5px]">
                  {t.hero.supportedDesktops.map((d) => (
                    <div
                      key={d}
                      className="flex items-center gap-2 rounded-[4px] border border-border bg-card px-3 py-1.5 font-medium text-foreground shadow-2xs"
                    >
                      <span className="h-1.5 w-1.5 rounded-full bg-brand-strong shrink-0" />
                      <span className="truncate">{d}</span>
                    </div>
                  ))}
                </div>
              </div>
            </Reveal>
          </div>

          <Reveal delay={0.1} className="lg:pl-1">
            <ConvertDemo />
          </Reveal>
        </div>
      </Container>
    </section>
  );
}

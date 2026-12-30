"use client";

import Link from "next/link";
import { ArrowRight, ExternalLink, ShieldCheck, Sparkles } from "lucide-react";
import { Container, Section } from "./section";
import { Reveal } from "./reveal";
import { useI18n } from "@/lib/i18n";
import { useKonvertVersion } from "@/lib/version";

export function WhatsNew() {
  const { t } = useI18n();
  const { version } = useKonvertVersion();
  const shippedLabel = t.whatsNew.shippedBadge.replace(/v\d+\.\d+\.\d+/, version);
  const perfLabel = t.whatsNew.hardeningBadge.replace(/v\d+\.\d+\.\d+/, version);
  const badgeLabel = t.whatsNew.badge.replace(/v\d+\.\d+\.\d+/, version);

  return (
    <Section id="yenilikler" className="relative border-b border-border bg-transparent">
      <Container>
        <Reveal>
          <div className="flex flex-col justify-between gap-6 lg:flex-row lg:items-end">
            <div className="max-w-[720px]">
              <p className="font-mono text-[11px] font-semibold tracking-widest text-brand-strong uppercase">
                04 / {badgeLabel}
              </p>
              <h2 className="mt-3 font-heading font-heading-expanded text-[1.95rem] font-bold tracking-tight text-foreground sm:text-[2.35rem]">
                {t.whatsNew.title}
              </h2>
              <p className="mt-3 text-[15px] leading-relaxed text-muted-foreground sm:text-base">
                {t.whatsNew.subtitle}
              </p>
            </div>

            <div className="flex flex-wrap items-center gap-2.5 shrink-0">
              <Link
                href="/roadmap"
                className="inline-flex h-9 items-center gap-2 rounded-[4px] bg-brand px-4 font-sans text-[13px] font-semibold text-white transition-colors hover:bg-[#0369a1]"
              >
                <span>{t.whatsNew.viewRoadmap}</span>
                <ArrowRight className="h-3.5 w-3.5" aria-hidden="true" />
              </Link>
              <a
                href="https://github.com/enesehs/konvert/releases"
                target="_blank"
                rel="noopener noreferrer"
                className="inline-flex h-9 items-center gap-2 rounded-[4px] border border-border bg-card px-4 font-sans text-[13px] font-medium text-foreground transition-colors hover:bg-muted"
              >
                <span>{t.whatsNew.viewReleases}</span>
                <ExternalLink className="h-3.5 w-3.5 text-muted-foreground" aria-hidden="true" />
              </a>
            </div>
          </div>
        </Reveal>

        <div className="mt-10 grid grid-cols-1 gap-6 lg:grid-cols-2">
          <Reveal delay={0.05}>
            <div className="surface-card flex h-full flex-col rounded-[6px] p-6">
              <div className="flex items-center justify-between gap-2 border-b border-border pb-4">
                <div className="flex items-center gap-2">
                  <Sparkles className="h-4 w-4 text-emerald-500" aria-hidden="true" />
                  <h3 className="font-sans text-[16px] font-semibold text-foreground">
                    {t.whatsNew.shippedTitle}
                  </h3>
                </div>
                <span className="shrink-0 rounded-[3px] border border-emerald-500/40 bg-emerald-500/15 px-2 py-0.5 font-mono text-[10.5px] font-bold text-emerald-600 dark:text-emerald-400">
                  {shippedLabel}
                </span>
              </div>
              <p className="mt-3 font-sans text-[13.5px] leading-relaxed text-muted-foreground">
                {t.whatsNew.shippedSubtitle}
              </p>

              <div className="mt-4 space-y-3">
                {t.whatsNew.shippedItems.map((item) => (
                  <div
                    key={item.title}
                    className="rounded-[5px] border border-border bg-background/70 p-4"
                  >
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <h4 className="font-sans text-[14px] font-semibold text-foreground">
                        {item.title}
                      </h4>
                      <span className="rounded-[3px] border border-border bg-muted px-2 py-0.5 font-mono text-[10.5px] text-brand-strong">
                        {item.flag}
                      </span>
                    </div>
                    <p className="mt-1.5 font-sans text-[13.5px] leading-relaxed text-muted-foreground">
                      {item.desc}
                    </p>
                  </div>
                ))}
              </div>
            </div>
          </Reveal>

          <Reveal delay={0.1}>
            <div className="surface-card flex h-full flex-col rounded-[6px] p-6">
              <div className="flex items-center justify-between gap-2 border-b border-border pb-4">
                <div className="flex items-center gap-2">
                  <ShieldCheck className="h-4 w-4 text-brand-strong" aria-hidden="true" />
                  <h3 className="font-sans text-[16px] font-semibold text-foreground">
                    {t.whatsNew.hardeningTitle}
                  </h3>
                </div>
                <span className="shrink-0 rounded-[3px] border border-brand/40 bg-brand/15 px-2 py-0.5 font-mono text-[10.5px] font-bold text-brand-strong">
                  {perfLabel}
                </span>
              </div>
              <p className="mt-3 font-sans text-[13.5px] leading-relaxed text-muted-foreground">
                {t.whatsNew.hardeningSubtitle}
              </p>

              <div className="mt-4 space-y-3">
                {t.whatsNew.hardeningItems.map((item) => (
                  <div
                    key={item.title}
                    className="rounded-[5px] border border-border bg-background/70 p-4"
                  >
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <h4 className="font-sans text-[14px] font-semibold text-foreground">
                        {item.title}
                      </h4>
                      <span className="rounded-[3px] border border-border bg-muted px-2 py-0.5 font-mono text-[10.5px] text-brand-strong">
                        {item.flag}
                      </span>
                    </div>
                    <p className="mt-1.5 text-[13px] leading-relaxed text-muted-foreground">
                      {item.desc}
                    </p>
                  </div>
                ))}
              </div>
            </div>
          </Reveal>
        </div>
      </Container>
    </Section>
  );
}

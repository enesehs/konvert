"use client";

import { Cpu, ShieldCheck, Code2, Github, ArrowUpRight, CheckCircle2, Minus, XCircle } from "lucide-react";
import { Container, Section } from "./section";
import { Reveal } from "./reveal";
import { useI18n } from "@/lib/i18n";
import { useKonvertVersion } from "@/lib/version";

export function TrustMetrics() {
  const { t } = useI18n();
  const { version } = useKonvertVersion();

  const cardIcons = [Cpu, ShieldCheck, Code2];
  const technicalSpecs = t.trustMetrics.specs;
  const cmp = t.trustMetrics.comparisonTable;

  return (
    <Section id="metrikler" className="relative border-b border-border bg-transparent">
      <Container>
        <Reveal>
          <div className="max-w-[740px]">
            <p className="font-mono text-[11px] font-semibold tracking-widest text-brand-strong uppercase">
              02 / {t.trustMetrics.badge}
            </p>
            <h2 className="mt-3 font-heading font-heading-expanded text-[1.95rem] font-bold tracking-tight text-foreground sm:text-[2.35rem]">
              {t.trustMetrics.title}
            </h2>
            <p className="mt-3 text-[15.5px] leading-relaxed text-muted-foreground">
              {t.trustMetrics.subtitle}
            </p>
          </div>
        </Reveal>

        <div className="mt-10 grid grid-cols-1 gap-5 md:grid-cols-3">
          {t.trustMetrics.cards.map((card, i) => {
            const Icon = cardIcons[i] || ShieldCheck;
            const spec = technicalSpecs[i];
            const isThirdCard = i === 2;

            return (
              <Reveal key={card.label} delay={0.06 * i}>
                <div className="surface-card flex h-full flex-col justify-between rounded-[6px] p-6">
                  <div>
                    <div className="flex items-center justify-between border-b border-border pb-3">
                      <span className="font-mono text-[11px] font-semibold text-brand-strong uppercase">
                        {card.tag}
                      </span>
                      <Icon className="h-4 w-4 text-muted-foreground" aria-hidden="true" />
                    </div>

                    <div className="mt-5">
                      <p className="font-heading font-heading-expanded text-[2.6rem] font-bold leading-none tracking-tight text-foreground">
                        {card.value}
                      </p>
                      <h3 className="mt-2.5 font-sans text-[15px] font-semibold text-foreground">
                        {card.label}
                      </h3>
                    </div>

                    <p className="mt-3 font-sans text-[14px] leading-relaxed text-muted-foreground">
                      {card.desc}
                    </p>

                    {isThirdCard && (
                      <div className="mt-4 border-t border-border pt-3">
                        <a
                          href="https://github.com/enesehs/konvert"
                          target="_blank"
                          rel="noopener noreferrer"
                          className="inline-flex items-center gap-1.5 font-mono text-[12px] font-medium text-brand-strong hover:underline transition-colors"
                        >
                          <Github className="h-3.5 w-3.5" aria-hidden="true" />
                          <span>github.com/enesehs/konvert</span>
                          <ArrowUpRight className="h-3 w-3 opacity-80" aria-hidden="true" />
                        </a>
                      </div>
                    )}
                  </div>

                  <div className="mt-6 border-t border-border pt-3 font-mono text-[11px] text-muted-foreground">
                    {spec}
                  </div>
                </div>
              </Reveal>
            );
          })}
        </div>

        {/* Konvert vs. Online Converters vs. Manual CLI Comparison Table */}
        <Reveal delay={0.12}>
          <div className="surface-card mt-8 overflow-hidden rounded-[6px]">
            <div className="flex flex-col gap-1 border-b border-border bg-muted/40 px-5 py-4 sm:flex-row sm:items-center sm:justify-between">
              <div>
                <h3 className="font-sans text-[15.5px] font-semibold text-foreground">
                  {cmp.title}
                </h3>
                <p className="mt-0.5 font-sans text-[13.5px] text-muted-foreground">
                  {cmp.subtitle}
                </p>
              </div>
              <span className="w-fit rounded-[3px] border border-brand/35 bg-brand/10 px-2.5 py-0.5 font-mono text-[10.5px] font-semibold text-brand-strong uppercase">
                {version}
              </span>
            </div>

            <div className="overflow-x-auto">
              <table className="w-full min-w-[640px] border-collapse text-left">
                <thead>
                  <tr className="border-b border-border bg-muted/20 font-mono text-[11px] uppercase tracking-wider text-muted-foreground">
                    <th className="px-5 py-3 font-semibold">{cmp.colFeature}</th>
                    <th className="px-5 py-3 font-semibold text-brand-strong bg-brand/[0.06]">
                      Konvert ({version})
                    </th>
                    <th className="px-5 py-3 font-semibold">{cmp.colOnline}</th>
                    <th className="px-5 py-3 font-semibold">{cmp.colCli}</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-border font-sans text-[13.5px]">
                  {cmp.rows.map((row) => (
                    <tr key={row.feature} className="transition-colors hover:bg-muted/25">
                      <td className="px-5 py-3.5 font-medium text-foreground">{row.feature}</td>
                      <td className="px-5 py-3.5 font-medium text-foreground bg-brand/[0.04]">
                        <span className="inline-flex items-center gap-2">
                          <CheckCircle2 className="h-4 w-4 shrink-0 text-emerald-500" aria-hidden="true" />
                          <span>{row.konvert}</span>
                        </span>
                      </td>
                      <td className="px-5 py-3.5 text-muted-foreground">
                        <span className="inline-flex items-center gap-2">
                          <XCircle className="h-4 w-4 shrink-0 text-rose-500/80" aria-hidden="true" />
                          <span>{row.online}</span>
                        </span>
                      </td>
                      <td className="px-5 py-3.5 text-muted-foreground">
                        <span className="inline-flex items-center gap-2">
                          <Minus className="h-4 w-4 shrink-0 text-amber-500/80" aria-hidden="true" />
                          <span>{row.cli}</span>
                        </span>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </div>
        </Reveal>
      </Container>
    </Section>
  );
}

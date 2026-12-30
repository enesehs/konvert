"use client";

import Link from "next/link";
import { ArrowLeft, CheckCircle2, Clock, ExternalLink, ShieldCheck } from "lucide-react";
import { Container } from "./section";
import { Reveal } from "./reveal";
import { useI18n } from "@/lib/i18n";
import { RoadmapStatus } from "@/lib/i18n/types";
import { cn } from "@/lib/utils";

const STATUS_STYLES: Record<
  RoadmapStatus,
  {
    badge: string;
    border: string;
    icon: React.ComponentType<{ className?: string }>;
  }
> = {
  shipped: {
    badge: "border-emerald-500/40 bg-emerald-500/15 text-emerald-600 dark:text-emerald-400",
    border: "border-l-emerald-500",
    icon: CheckCircle2,
  },
  hardening: {
    badge: "border-brand/40 bg-brand/15 text-brand-strong",
    border: "border-l-brand",
    icon: ShieldCheck,
  },
  planned: {
    badge: "border-amber-500/40 bg-amber-500/15 text-amber-600 dark:text-amber-400",
    border: "border-l-amber-500",
    icon: Clock,
  },
};

export function RoadmapContent() {
  const { t } = useI18n();

  return (
    <section className="py-12 sm:py-16 lg:py-20">
      <Container>
        <Reveal>
          <div className="flex flex-col justify-between gap-6 border-b border-border pb-8 lg:flex-row lg:items-end">
            <div className="max-w-[740px]">
              <Link
                href="/"
                className="inline-flex items-center gap-1.5 font-mono text-[11.5px] text-muted-foreground transition-colors hover:text-brand-strong"
              >
                <ArrowLeft className="h-3.5 w-3.5" aria-hidden="true" />
                <span>{t.roadmap.backHome}</span>
              </Link>

              <p className="mt-5 font-mono text-[11px] font-semibold tracking-widest text-brand-strong uppercase">
                {t.roadmap.badge}
              </p>
              <h1 className="mt-3 font-heading font-heading-expanded text-[2rem] font-bold tracking-tight text-foreground sm:text-[2.6rem]">
                {t.roadmap.title}
              </h1>
              <p className="mt-3 text-[15px] leading-relaxed text-muted-foreground sm:text-base">
                {t.roadmap.subtitle}
              </p>
            </div>

            <div className="flex flex-wrap items-center gap-2.5 shrink-0">
              <a
                href="https://github.com/enesehs/konvert/releases"
                target="_blank"
                rel="noopener noreferrer"
                className="inline-flex h-9 items-center gap-2 rounded-[2px] border border-border bg-card px-4 font-mono text-[12px] font-medium text-foreground transition-colors hover:bg-muted"
              >
                <span>{t.roadmap.viewReleases}</span>
                <ExternalLink className="h-3.5 w-3.5 text-muted-foreground" aria-hidden="true" />
              </a>
              <a
                href="https://github.com/enesehs/konvert/issues"
                target="_blank"
                rel="noopener noreferrer"
                className="inline-flex h-9 items-center gap-2 rounded-[2px] border border-border bg-card px-4 font-mono text-[12px] font-medium text-foreground transition-colors hover:bg-muted"
              >
                <span>{t.roadmap.viewIssues}</span>
                <ExternalLink className="h-3.5 w-3.5 text-muted-foreground" aria-hidden="true" />
              </a>
            </div>
          </div>
        </Reveal>

        <div className="mt-10 space-y-8">
          {t.roadmap.milestones.map((milestone, idx) => {
            const style = STATUS_STYLES[milestone.status];
            const Icon = style.icon;

            return (
              <Reveal key={milestone.version} delay={0.05 * idx}>
                <div
                  className={cn(
                    "rounded-[2px] border border-border border-l-4 bg-card p-6 sm:p-8",
                    style.border
                  )}
                >
                  <div className="flex flex-col justify-between gap-4 border-b border-border pb-5 sm:flex-row sm:items-center">
                    <div>
                      <div className="flex flex-wrap items-center gap-2.5">
                        <span className="font-heading font-heading-expanded text-[1.4rem] font-bold text-foreground">
                          {milestone.version}
                        </span>
                        <span
                          className={cn(
                            "inline-flex items-center gap-1.5 rounded-[2px] border px-2 py-0.5 font-mono text-[10.5px] font-bold uppercase",
                            style.badge
                          )}
                        >
                          <Icon className="h-3 w-3" aria-hidden="true" />
                          <span>{milestone.statusLabel}</span>
                        </span>
                      </div>
                      <h2 className="mt-2 font-heading font-heading-expanded text-[1.15rem] font-bold text-foreground">
                        {milestone.title}
                      </h2>
                      <p className="mt-1.5 max-w-[780px] text-[14px] leading-relaxed text-muted-foreground">
                        {milestone.subtitle}
                      </p>
                    </div>
                    <div className="shrink-0 font-mono text-[11px] text-muted-foreground">
                      {milestone.dateOrPhase}
                    </div>
                  </div>

                  <div className="mt-5 grid grid-cols-1 gap-3.5 md:grid-cols-2">
                    {milestone.items.map((item) => (
                      <div
                        key={item.title}
                        className="flex flex-col justify-between rounded-[5px] border border-border bg-background/70 p-4"
                      >
                        <div>
                          <div className="flex items-start justify-between gap-2">
                            <h3 className="font-sans text-[14px] font-semibold text-foreground">
                              {item.title}
                            </h3>
                            <span className="shrink-0 rounded-[3px] border border-border bg-muted px-2 py-0.5 font-mono text-[10.5px] text-brand-strong">
                              {item.tag}
                            </span>
                          </div>
                          <p className="mt-2 font-sans text-[13.5px] leading-relaxed text-muted-foreground">
                            {item.desc}
                          </p>
                        </div>
                      </div>
                    ))}
                  </div>
                </div>
              </Reveal>
            );
          })}
        </div>
      </Container>
    </section>
  );
}

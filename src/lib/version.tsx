"use client";

import * as React from "react";

const FALLBACK_VERSION = "v0.6.3";
const VERSION_URL =
  "https://raw.githubusercontent.com/enesehs/konvert/main/VERSION";

interface VersionContextValue {
  version: string;
  bareVersion: string;
}

const VersionContext = React.createContext<VersionContextValue>({
  version: FALLBACK_VERSION,
  bareVersion: FALLBACK_VERSION.replace(/^v/, ""),
});

export function VersionProvider({ children }: { children: React.ReactNode }) {
  const [version, setVersion] = React.useState<string>(FALLBACK_VERSION);

  React.useEffect(() => {
    let active = true;
    fetch(VERSION_URL)
      .then((res) => {
        if (!res.ok) throw new Error(`HTTP ${res.status}`);
        return res.text();
      })
      .then((text) => {
        const trimmed = text.trim();
        if (
          active &&
          trimmed &&
          !trimmed.includes("404") &&
          !trimmed.includes("<html")
        ) {
          const normalized = trimmed.startsWith("v") ? trimmed : `v${trimmed}`;
          setVersion(normalized);
        }
      })
      .catch(() => {});

    return () => {
      active = false;
    };
  }, []);

  const value = React.useMemo(
    () => ({
      version,
      bareVersion: version.replace(/^v/, ""),
    }),
    [version]
  );

  return (
    <VersionContext.Provider value={value}>{children}</VersionContext.Provider>
  );
}

export function useKonvertVersion() {
  return React.useContext(VersionContext);
}

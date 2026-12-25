export type V6sRole = "wiredMouse" | "receiver";

export interface V6sOverviewLike {
  role: V6sRole;
  snapshot: {
    activeProfileIndex: number;
  };
}

export interface V6sWriteOutcomeLike<TOverview extends V6sOverviewLike> {
  success: boolean;
  restoredOnFailure: boolean | null;
  overview: TOverview | null;
}

export function v6sDeviceIdForRole(role: V6sRole): "scyrox-v6s-wired" | "scyrox-v6s-receiver" {
  return role === "wiredMouse" ? "scyrox-v6s-wired" : "scyrox-v6s-receiver";
}

export function v6sOverviewMatchesDevice(
  overview: V6sOverviewLike | null | undefined,
  deviceId: string | null | undefined,
): boolean {
  if (!overview) return false;
  if (!deviceId || !deviceId.startsWith("scyrox-v6s-")) return true;
  return v6sDeviceIdForRole(overview.role) === deviceId;
}

export interface V6sHydrationDeps<TOverview extends V6sOverviewLike> {
  readCached: (deviceId: string | null) => Promise<TOverview | null>;
  readHardware: () => Promise<TOverview | null>;
}

export interface V6sHydrationController<TOverview extends V6sOverviewLike> {
  hydrate: (deviceId: string | null) => Promise<{ overview: TOverview | null; source: "cache" | "hardware" }>;
  forceRefresh: () => Promise<TOverview | null>;
  syncCached: (deviceId: string | null) => Promise<TOverview | null>;
  syncAfterProfileSwitch: (deviceId: string | null, expectedSlot: number) => Promise<TOverview | null>;
  shouldRefreshAfterWriteOutcome: (outcome: V6sWriteOutcomeLike<TOverview>) => boolean;
}

/**
 * Coordinates cache-first hydration and single-flight hardware reads for the
 * Scyrox V6S page so page/mode navigation never causes duplicate HID reads.
 */
export function createV6sHydrationController<TOverview extends V6sOverviewLike>(
  deps: V6sHydrationDeps<TOverview>,
): V6sHydrationController<TOverview> {
  let inflightHardwareRead: Promise<TOverview | null> | null = null;

  const forceRefresh = async (): Promise<TOverview | null> => {
    if (inflightHardwareRead) {
      return inflightHardwareRead;
    }
    const pending = deps.readHardware().finally(() => {
      if (inflightHardwareRead === pending) {
        inflightHardwareRead = null;
      }
    });
    inflightHardwareRead = pending;
    return pending;
  };

  const syncCached = async (deviceId: string | null): Promise<TOverview | null> => {
    const cached = await deps.readCached(deviceId);
    return v6sOverviewMatchesDevice(cached, deviceId) ? cached : null;
  };

  const hydrate = async (
    deviceId: string | null,
  ): Promise<{ overview: TOverview | null; source: "cache" | "hardware" }> => {
    const cached = await syncCached(deviceId);
    if (cached) {
      return { overview: cached, source: "cache" };
    }
    const fresh = await forceRefresh();
    return { overview: fresh, source: "hardware" };
  };

  const syncAfterProfileSwitch = async (
    deviceId: string | null,
    expectedSlot: number,
  ): Promise<TOverview | null> => {
    const cached = await syncCached(deviceId);
    if (cached && cached.snapshot.activeProfileIndex + 1 === expectedSlot) {
      return cached;
    }
    return forceRefresh();
  };

  const shouldRefreshAfterWriteOutcome = (outcome: V6sWriteOutcomeLike<TOverview>): boolean => {
    return !outcome.success && outcome.restoredOnFailure === true && outcome.overview === null;
  };

  return {
    hydrate,
    forceRefresh,
    syncCached,
    syncAfterProfileSwitch,
    shouldRefreshAfterWriteOutcome,
  };
}

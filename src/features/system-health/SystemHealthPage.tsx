// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useAppInfo } from "@/lib/ipc";
import { formatBytes } from "@/lib/format";
import { Button } from "@/components/ui/button";
import { DatabaseHealth } from "./DatabaseHealth";
import { BackupStatus } from "./BackupStatus";
import { AiHealth } from "./AiHealth";

export function SystemHealthPage() {
  const info = useAppInfo();
  return (
    <section className="flex min-w-0 flex-col gap-4">
      <h1>System health</h1>
      <AiHealth />
      <DatabaseHealth />
      <div className="grid items-start gap-4 lg:grid-cols-2">
        <BackupStatus />
        <section
          className="diagnostic my-0 min-w-0"
          aria-label="Application information"
          role="region"
        >
          <h2 className="mb-3">Application information</h2>
          {info.isPending ? (
            <p role="status">Loading application information…</p>
          ) : info.isError ? (
            <div role="alert">
              <p>Unable to load application information.</p>
              <Button
                variant="outline"
                onClick={() => {
                  void info.refetch();
                }}
              >
                Retry application information
              </Button>
            </div>
          ) : (
            <dl className="m-0 grid grid-cols-2 gap-x-4 gap-y-3 text-sm">
              <div>
                <dt>App</dt>
                <dd className="mt-1 mb-0">{info.data.name}</dd>
              </div>
              <div>
                <dt>Version</dt>
                <dd className="mt-1 mb-0">{info.data.version}</dd>
              </div>
              <div>
                <dt>Database schema</dt>
                <dd className="mt-1 mb-0">v{info.data.schema_version}</dd>
              </div>
              <div>
                <dt>Device type</dt>
                <dd className="mt-1 mb-0 capitalize">
                  {info.data.platform} · {info.data.architecture}
                </dd>
              </div>
              <div>
                <dt>SQLite version</dt>
                <dd className="mt-1 mb-0">{info.data.sqlite_version}</dd>
              </div>
              <div>
                <dt>Database size</dt>
                <dd className="mt-1 mb-0">
                  {formatBytes(info.data.database_size_bytes)}
                  <span className="block text-xs text-muted-foreground">
                    SQLite page count × page size
                  </span>
                </dd>
              </div>
              <div>
                <dt>App executable</dt>
                <dd className="mt-1 mb-0">
                  {formatBytes(info.data.app_binary_size_bytes)}
                  <span className="block text-xs text-muted-foreground">
                    Bundle assets not included
                  </span>
                </dd>
              </div>
              <div>
                <dt>Network address</dt>
                <dd className="mt-1 mb-0">Not collected for privacy</dd>
              </div>
              <div className="col-span-2 min-w-0">
                <dt>Device ID</dt>
                <dd className="mt-1 mb-0 break-all">{info.data.device_id}</dd>
              </div>
            </dl>
          )}
        </section>
      </div>
    </section>
  );
}

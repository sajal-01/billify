// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import {
  FileDown,
  HardDriveDownload,
  HardDriveUpload,
  Save,
} from "lucide-react";
import { useId, useState, type ComponentProps } from "react";
import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { useForm } from "react-hook-form";
import { useTranslation } from "react-i18next";
import { z } from "zod";
import { PageActions } from "@/components/common/PageActions";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogTitle,
  DialogTrigger,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { IpcError } from "@/lib/ipc";
import type { BackupStatus_Serialize } from "@/types/generated/bindings";
import {
  backupCommands,
  backupStatusKey,
  useBackupStatus,
} from "../api/backup-api";
import { BackupStatusSummary } from "../components/BackupStatusSummary";

const minBackupSetting = 1;
const maxBackupSetting = 365;
const backupSetting = z
  .int({ error: "backup.settingRange" })
  .min(minBackupSetting, { error: "backup.settingRange" })
  .max(maxBackupSetting, { error: "backup.settingRange" });
const settingsSchema = z.object({
  retention_count: backupSetting,
  warning_days: backupSetting,
});
const backupPassword = z
  .string()
  .refine((value) => new TextEncoder().encode(value).byteLength <= 1024, {
    message: "backup.passwordTooLong",
  });
const passwordFields = z.object({
  password: backupPassword,
  confirmation: backupPassword,
  replaceConfirmed: z.boolean(),
});
type PasswordValues = z.infer<typeof passwordFields>;
const passwordDefaults: PasswordValues = {
  password: "",
  confirmation: "",
  replaceConfirmed: false,
};
const createSchema = passwordFields.refine(
  ({ password, confirmation }) => password === confirmation,
  { path: ["confirmation"], message: "backup.passwordMismatch" },
);
const restoreSchema = passwordFields.refine(
  ({ replaceConfirmed }) => replaceConfirmed,
  {
    path: ["replaceConfirmed"],
    message: "backup.confirmRequired",
  },
);

type BackupOperation = "create" | "restore";

export function DataBackupSection() {
  const { t } = useTranslation();
  const query = useBackupStatus();

  return (
    <section className="max-w-3xl space-y-4">
      <h2>{t("backup.title")}</h2>
      {query.isPending ? (
        <p role="status">{t("backup.loading")}</p>
      ) : query.isError && !query.data ? (
        <div className="space-y-2">
          <p role="alert">{t("backup.loadError")}</p>
          <Button variant="outline" onClick={() => void query.refetch()}>
            {t("backup.retry")}
          </Button>
        </div>
      ) : query.data ? (
        <BackupControls status={query.data} />
      ) : null}
    </section>
  );
}


function BackupControls({ status }: { status: BackupStatus_Serialize }) {
  const { t } = useTranslation();
  const client = useQueryClient();
  const [pending, setPending] = useState(false);
  const [message, setMessage] = useState("");
  const [error, setError] = useState("");
  const form = useForm({
    resolver: zodResolver(settingsSchema),
    values: status.settings,
  });
  const { errors, isSubmitting } = form.formState;
  const disabled = pending || isSubmitting || status.restore_pending;
  const refreshStatus = () =>
    client.invalidateQueries({ queryKey: backupStatusKey });

  async function runAction(
    operation: BackupOperation | "export",
    password: string | null = null,
  ) {
    setPending(true);
    setMessage("");
    setError("");
    try {
      const result = await (operation === "export"
        ? backupCommands.saveExport()
        : backupCommands[operation](password));
      if (result === null) return;
      setMessage(result.message);
      if (operation === "restore" || result.restart_required) {
        // Rust applies the restore and restarts. Keep unrelated queries intact.
        await client.cancelQueries({ queryKey: backupStatusKey });
        client.setQueryData<BackupStatus_Serialize>(
          backupStatusKey,
          (current) => current && { ...current, restore_pending: true },
        );
      }
      if (operation !== "export") {
        void refreshStatus();
      }
    } catch (failure) {
      if (operation !== "export") throw failure;
      const code = failure instanceof IpcError ? failure.code : undefined;
      setError(
        code === "DESTINATION_EXISTS"
          ? "backup.exportExists"
          : code === "INVALID_DESTINATION"
            ? "backup.exportInvalidDestination"
            : "backup.exportError",
      );
    } finally {
      setPending(false);
    }
  }

  return (
    <>
      <form
        className="diagnostic space-y-4"
        noValidate
        onSubmit={(event) =>
          void form.handleSubmit(async (settings) => {
            setMessage("");
            setError("");
            try {
              await backupCommands.setSettings(settings);
              await refreshStatus();
              setMessage(t("backup.settingsSaved"));
            } catch {
              setError("backup.saveError");
            }
          })(event)
        }
      >
        <h3 className="text-lg font-semibold">{t("backup.settingsTitle")}</h3>
        <fieldset disabled={disabled} className="grid gap-4 sm:grid-cols-2">
          <BackupField
            {...form.register("retention_count", { valueAsNumber: true })}
            type="number"
            min={minBackupSetting}
            max={maxBackupSetting}
            step={1}
            label={t("backup.retention")}
            error={errors.retention_count?.message}
          />
          <BackupField
            {...form.register("warning_days", { valueAsNumber: true })}
            type="number"
            min={minBackupSetting}
            max={maxBackupSetting}
            step={1}
            label={t("backup.warningDays")}
            error={errors.warning_days?.message}
          />
        </fieldset>
        <PageActions>
          <Button type="submit" disabled={disabled}>
            <Save aria-hidden="true" className="size-4" />
            {t(isSubmitting ? "backup.working" : "backup.saveSettings")}
          </Button>
        </PageActions>
      </form>
      <div className="diagnostic space-y-3">
        <h3 className="text-lg font-semibold">{t("backup.actionsTitle")}</h3>
        <p>{t("backup.saveLocation")}</p>
        {!status.native_dialogs && <p>{t("backup.restoreFolder")}</p>}
        <p>{t("backup.exportLocation")}</p>
        <PageActions>
          <PasswordDialog
            operation="create"
            disabled={disabled}
            onSubmit={runAction}
          />
          <PasswordDialog
            operation="restore"
            disabled={disabled}
            onSubmit={runAction}
          />
          <Button
            variant="info"
            disabled={disabled}
            onClick={() => void runAction("export")}
          >
            <FileDown aria-hidden="true" className="size-4" />
            {t("backup.export")}
          </Button>
        </PageActions>
        <div className="space-y-2 font-bold">
          <BackupStatusSummary status={status} />
        </div>
      </div>
      {pending && <p role="status">{t("backup.working")}</p>}
      {message && (
        <p role="status" className="wrap-break-words">
          {message}
        </p>
      )}
      {error && (
        <p role="alert" className="text-destructive">
          {t(error)}
        </p>
      )}
    </>
  );
}

function restoreErrorKey(error: unknown) {
  switch (error instanceof IpcError ? error.code : undefined) {
    case "BACKUP_PASSWORD_REQUIRED":
      return "backup.passwordRequired";
    case "BACKUP_DECRYPT_FAILED":
      return "backup.decryptError";
    case "BACKUP_NOT_ENCRYPTED":
      return "backup.notEncrypted";
    default:
      return "backup.restoreError";
  }
}

function PasswordDialog({
  operation,
  disabled,
  onSubmit,
}: {
  operation: BackupOperation;
  disabled: boolean;
  onSubmit: (
    operation: BackupOperation,
    password: string | null,
  ) => Promise<void>;
}) {
  const { t } = useTranslation();
  const isRestore = operation === "restore";
  const [open, setOpen] = useState(false);
  const [error, setError] = useState("");
  const form = useForm({
    resolver: zodResolver(isRestore ? restoreSchema : createSchema),
    defaultValues: passwordDefaults,
  });
  const { errors, isSubmitting } = form.formState;
  const confirmId = useId();
  const title = t(isRestore ? "backup.restore" : "backup.create");
  const ActionIcon = isRestore ? HardDriveUpload : HardDriveDownload;

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (isSubmitting) return;
        if (!next) {
          form.reset();
          setError("");
        }
        setOpen(next);
      }}
    >
      <DialogTrigger
        render={
          <Button
            variant={isRestore ? "outline" : "default"}
            disabled={disabled}
          />
        }
      >
        <ActionIcon aria-hidden="true" className="size-4" />
        {title}
      </DialogTrigger>
      <DialogContent
        showCloseButton={false}
        className="max-h-[90dvh] overflow-y-auto"
      >
        <DialogTitle>{title}</DialogTitle>
        <DialogDescription>
          {t(isRestore ? "backup.restoreWarning" : "backup.encryptionWarning")}
        </DialogDescription>
        <form
          className="space-y-4"
          noValidate
          onSubmit={(event) =>
            void form.handleSubmit(async ({ password }) => {
              setError("");
              try {
                await onSubmit(operation, password === "" ? null : password);
                setOpen(false);
              } catch (failure) {
                setError(
                  isRestore ? restoreErrorKey(failure) : "backup.createError",
                );
              } finally {
                form.reset();
              }
            })(event)
          }
        >
          <fieldset disabled={isSubmitting} className="space-y-3">
            <BackupField
              {...form.register("password")}
              type="password"
              autoComplete={isRestore ? "off" : "new-password"}
              label={t(
                isRestore
                  ? "backup.restorePassword"
                  : "backup.optionalPassword",
              )}
              error={errors.password?.message}
            />
            {isRestore ? (
              <div>
                <label className="flex items-start gap-2">
                  <input
                    {...form.register("replaceConfirmed")}
                    type="checkbox"
                    className="mt-0.5"
                    aria-invalid={!!errors.replaceConfirmed}
                    aria-describedby={
                      errors.replaceConfirmed ? confirmId : undefined
                    }
                  />
                  {t("backup.confirmReplace")}
                </label>
                {errors.replaceConfirmed?.message && (
                  <p id={confirmId} role="alert" className="text-destructive">
                    {t(errors.replaceConfirmed.message)}
                  </p>
                )}
              </div>
            ) : (
              <BackupField
                {...form.register("confirmation")}
                type="password"
                autoComplete="new-password"
                label={t("backup.confirmPassword")}
                error={errors.confirmation?.message}
              />
            )}
          </fieldset>
          {error && (
            <p role="alert" className="text-destructive">
              {t(error)}
            </p>
          )}
          <DialogFooter>
            <DialogClose
              render={
                <Button
                  type="button"
                  variant="destructive"
                  disabled={isSubmitting}
                />
              }
            >
              {t("backup.cancel")}
            </DialogClose>
            <Button
              type="submit"
              disabled={isSubmitting}
              variant={isRestore ? "destructive" : "default"}
            >
              {isSubmitting ? t("backup.working") : title}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}

function BackupField({
  label,
  error,
  ...props
}: ComponentProps<typeof Input> & { label: string; error?: string }) {
  const { t } = useTranslation();
  const id = useId();
  return (
    <div className="space-y-2">
      <Label htmlFor={id}>{label}</Label>
      <Input
        {...props}
        id={id}
        aria-invalid={!!error}
        aria-describedby={error ? `${id}-error` : undefined}
      />
      {error && (
        <p id={`${id}-error`} role="alert" className="text-sm text-destructive">
          {t(error)}
        </p>
      )}
    </div>
  );
}

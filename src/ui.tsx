import { Button as Primitive } from "@base-ui/react/button";
import { Dialog } from "@base-ui/react/dialog";
import { cva, type VariantProps } from "class-variance-authority";
import { clsx } from "clsx";
import { twMerge } from "tailwind-merge";
import {
  X,
  FolderOpen,
  Copy,
  FolderPlus,
  ScanLine,
  ShieldCheck,
} from "lucide-react";
import type { ComponentProps, ReactNode } from "react";
import { api } from "./api";
import { useWorkspace } from "./state";
import { bytes, type Size } from "./model";

const button = cva(
  "inline-flex items-center justify-center gap-2 whitespace-nowrap rounded-md font-medium transition-colors focus-visible:outline-2 disabled:pointer-events-none disabled:opacity-45",
  {
    variants: {
      variant: {
        primary: "btn-primary",
        outline: "btn-outline",
        ghost: "btn-ghost",
        icon: "btn-icon",
      },
      size: { sm: "h-8 px-3 text-xs", default: "h-9 px-3.5 text-[13px]" },
    },
    defaultVariants: { variant: "outline", size: "default" },
  },
);
export function Button({
  className,
  variant,
  size,
  ...props
}: ComponentProps<typeof Primitive> & VariantProps<typeof button>) {
  return (
    <Primitive
      {...props}
      className={twMerge(clsx(button({ variant, size }), className))}
    />
  );
}
export function Modal({
  title,
  children,
  onClose,
}: {
  title: string;
  children: ReactNode;
  onClose: () => void;
}) {
  return (
    <Dialog.Root
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
    >
      <Dialog.Portal>
        <Dialog.Backdrop className="backdrop" />
        <Dialog.Popup className="modal">
          <div className="flex items-center justify-between mb-4">
            <Dialog.Title className="text-lg font-semibold">
              {title}
            </Dialog.Title>
            <Button variant="icon" aria-label="Close" onClick={onClose}>
              <X />
            </Button>
          </div>
          {children}
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
export function Space({ size }: { size: Size }) {
  const { units } = useWorkspace((s) => s.config.settings);
  return (
    <span
      className="tabular-nums whitespace-nowrap"
      title={
        bytes(size.apparent, units) +
        " apparent • " +
        size.allocated.toLocaleString() +
        " bytes allocated"
      }
    >
      {bytes(size.allocated, units)}
    </span>
  );
}
export function FolderActions({ id, path }: { id: number; path: string }) {
  const report = useWorkspace((s) => s.report);
  const fixture = useWorkspace((s) => s.config.fixture);
  if (fixture) return null;
  const error = (e: unknown) => useWorkspace.setState({ error: String(e) });
  return (
    <div className="flex gap-1">
      <Button
        variant="icon"
        title="Open folder"
        aria-label="Open folder"
        onClick={() => api.open(report!.id, id).catch(error)}
      >
        <FolderOpen />
      </Button>
      <Button
        variant="icon"
        title="Copy path"
        aria-label="Copy path"
        onClick={() =>
          navigator.clipboard
            .writeText(path)
            .then(() => useWorkspace.setState({ message: "Path copied" }))
            .catch(error)
        }
      >
        <Copy />
      </Button>
    </div>
  );
}
export function Choose({ primary = false }: { primary?: boolean }) {
  const busy = useWorkspace((s) => s.busy);
  const update = useWorkspace((s) => s.update);
  const fixture = useWorkspace((s) => s.config.fixture);
  if (fixture) return null;
  return (
    <Button
      variant={primary ? "primary" : "outline"}
      disabled={busy}
      onClick={() =>
        update(() => api.choose(useWorkspace.getState().config.generation))
      }
    >
      <FolderPlus />
      Choose folders
    </Button>
  );
}
export function Empty({
  title = "No scan yet",
  detail = "Select folders and run a scan to see results.",
}: {
  title?: string;
  detail?: string;
}) {
  const scan = useWorkspace((s) => s.scan);
  const busy = useWorkspace((s) => s.busy);
  return (
    <div className="panel empty">
      <ScanLine size={32} />
      <h2>{title}</h2>
      <p>{detail}</p>
      <Button variant="primary" disabled={busy} onClick={() => scan()}>
        <ScanLine />
        Scan folders
      </Button>
    </div>
  );
}
export function ReadOnly() {
  const fixture = useWorkspace((s) => s.config.fixture);
  return (
    <span className="inline-flex items-center gap-1.5 text-xs muted">
      <ShieldCheck size={15} />
      {fixture ? "Synthetic fixture only" : "Read-only"}
    </span>
  );
}

import { useState } from "react";
import { Check, Circle, ExternalLink, Layers } from "lucide-react";
import { api } from "../lib/ipc";
import { useStore } from "../lib/store";
import { Button, Pill, Row, Section } from "./primitives";

export function AndroidSetupCard() {
  const perms = useStore((s) => s.androidPerms);
  const [err, setErr] = useState<string | null>(null);

  const run = async (fn: () => Promise<void>) => {
    try {
      setErr(null);
      await fn();
    } catch (e) {
      setErr(String(e));
    }
  };

  const overlay = !!perms?.overlay;
  const accessibility = !!perms?.accessibility;
  const capture = !!perms?.capture;
  const hudVisible = !!perms?.hud_visible;

  return (
    <Section title="Android Permissions">
      <Row
        title={<Status label="Display over other apps" done={overlay} />}
        sub="Required to show the floating pill and area picker over Roblox."
        right={
          overlay ? (
            <Pill tone="ok">granted</Pill>
          ) : (
            <Button size="sm" kind="primary" onClick={() => run(api.androidRequestOverlay)}>
              Allow
            </Button>
          )
        }
      />
      <Row
        title={<Status label="Accessibility service" done={accessibility} />}
        sub="Required for touch hold/release and detecting Roblox. On Android 13+, open App Info → ⋮ → Allow restricted settings first."
        right={
          accessibility ? (
            <Pill tone="ok">enabled</Pill>
          ) : (
            <div className="flex gap-1.5">
              <Button size="sm" kind="ghost" onClick={() => run(api.androidOpenAppInfo)}>
                App Info
              </Button>
              <Button size="sm" kind="primary" onClick={() => run(api.androidOpenAccessibility)}>
                Enable
              </Button>
            </div>
          )
        }
      />
      <Row
        title={<Status label="Screen capture" done={capture} />}
        sub="Reads the fishing bar colors via MediaProjection. Granted per session."
        right={
          capture ? (
            <Pill tone="ok">active</Pill>
          ) : (
            <Button size="sm" kind="primary" onClick={() => run(api.androidRequestCapture)}>
              Start
            </Button>
          )
        }
      />
      <div className="px-4 py-3 flex flex-wrap gap-2">
        <Button
          size="sm"
          kind={hudVisible ? "default" : "primary"}
          disabled={!overlay}
          icon={<Layers size={13} />}
          onClick={() => run(() => api.androidHudShow(!hudVisible))}
        >
          {hudVisible ? "Hide Floating Pill" : "Show Floating Pill"}
        </Button>
        <Button size="sm" icon={<ExternalLink size={13} />} onClick={() => run(api.androidLaunchRoblox)}>
          Open Roblox
        </Button>
        {err && <div className="w-full text-[11px] text-warn mt-1">{err}</div>}
      </div>
    </Section>
  );
}

function Status({ done, label }: { done: boolean; label: string }) {
  return (
    <span className="inline-flex items-center gap-2">
      {done ? <Check size={14} className="text-ok" /> : <Circle size={14} className="text-fg-mute" />}
      {label}
    </span>
  );
}

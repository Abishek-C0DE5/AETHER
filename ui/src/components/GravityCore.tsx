import React, { useEffect, useRef, useState } from 'react';
import { Flame, RotateCcw, Shield, Snowflake, Sparkles, X } from 'lucide-react';
import {
  AppRule,
  AppTelemetry,
  cleanAppName,
  formatMB,
  TelemetrySnapshot,
} from '../types';

interface GravityCoreProps {
  snapshot: TelemetrySnapshot;
  onSetRule: (exeName: string, rule: AppRule) => void;
  onManualPark: (exeKey: string) => void;
  onManualRestore: (exeKey: string) => void;
}

interface NodePosition {
  app: AppTelemetry;
  x: number;
  y: number;
  radius: number;
  ring: 'center' | 'inner' | 'outer';
}

interface PopoverState {
  exeKey: string;
  x: number;
  y: number;
}

export const GravityCore: React.FC<GravityCoreProps> = ({
  snapshot,
  onSetRule,
  onManualPark,
  onManualRestore,
}) => {
  const containerRef = useRef<HTMLDivElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const snapshotRef = useRef<TelemetrySnapshot>(snapshot);
  const nodesRef = useRef<NodePosition[]>([]);
  const hoveredExeRef = useRef<string | null>(null);
  const prevFocusedRef = useRef<string | null>(snapshot.focused_exe);
  const shockwaveRef = useRef<number>(0); // 0..1 expansion

  const [hoveredApp, setHoveredApp] = useState<{
    app: AppTelemetry;
    x: number;
    y: number;
  } | null>(null);
  const [selected, setSelected] = useState<PopoverState | null>(null);

  // Sync latest snapshot into animation ref without restarting rAF loop
  useEffect(() => {
    if (
      snapshot.focused_exe &&
      snapshot.focused_exe !== prevFocusedRef.current
    ) {
      shockwaveRef.current = 0.01;
      prevFocusedRef.current = snapshot.focused_exe;
    }
    snapshotRef.current = snapshot;
  }, [snapshot]);

  // Preload extracted Windows icons into HTMLImageElement cache for crisp 60fps canvas rendering
  const imageCacheRef = useRef<Map<string, HTMLImageElement>>(new Map());
  useEffect(() => {
    for (const app of snapshot.apps) {
      if (app.icon_data_url && !imageCacheRef.current.has(app.exe_key)) {
        const img = new Image();
        img.src = app.icon_data_url;
        imageCacheRef.current.set(app.exe_key, img);
      }
    }
  }, [snapshot.apps]);

  // 60fps Gravity Core Canvas Animation Loop
  useEffect(() => {
    let rafId = 0;
    const startTime = performance.now();

    const draw = (now: number) => {
      const canvas = canvasRef.current;
      const container = containerRef.current;
      if (!canvas || !container) {
        rafId = requestAnimationFrame(draw);
        return;
      }

      const rect = container.getBoundingClientRect();
      const dpr = Math.min(window.devicePixelRatio || 1, 2);
      const width = Math.max(300, Math.floor(rect.width));
      const height = Math.max(260, Math.floor(rect.height));

      if (canvas.width !== Math.floor(width * dpr) || canvas.height !== Math.floor(height * dpr)) {
        canvas.width = Math.floor(width * dpr);
        canvas.height = Math.floor(height * dpr);
      }

      const ctx = canvas.getContext('2d');
      if (!ctx) {
        rafId = requestAnimationFrame(draw);
        return;
      }

      ctx.save();
      ctx.scale(dpr, dpr);
      ctx.clearRect(0, 0, width, height);

      const t = (now - startTime) * 0.001;
      const snap = snapshotRef.current;
      const cx = width * 0.5;
      const cy = height * 0.5;
      const minDim = Math.min(width, height);
      const coreRadius = Math.max(44, Math.min(64, minDim * 0.145));
      const innerOrbit = Math.max(coreRadius + 56, minDim * 0.285);
      const outerOrbit = Math.max(innerOrbit + 58, minDim * 0.425);

      const active = snap.enabled;

      // 1. Subtle radial coordinate grid
      ctx.save();
      ctx.strokeStyle = active
        ? 'rgba(0, 240, 255, 0.06)'
        : 'rgba(148, 163, 184, 0.05)';
      ctx.lineWidth = 1;

      for (let i = 0; i < 12; i++) {
        const ang = (i * Math.PI) / 6;
        ctx.beginPath();
        ctx.moveTo(cx + Math.cos(ang) * (coreRadius + 12), cy + Math.sin(ang) * (coreRadius + 12));
        ctx.lineTo(cx + Math.cos(ang) * (outerOrbit + 36), cy + Math.sin(ang) * (outerOrbit + 36));
        ctx.stroke();
      }
      ctx.restore();

      // 2. Orbital Tracks (Inner Active/Protected Ring + Outer Stasis Ring)
      // Inner Orbit
      ctx.save();
      ctx.beginPath();
      ctx.arc(cx, cy, innerOrbit, 0, Math.PI * 2);
      ctx.strokeStyle = active
        ? 'rgba(0, 240, 255, 0.18)'
        : 'rgba(148, 163, 184, 0.12)';
      ctx.lineWidth = 1.25;
      ctx.setLineDash([4, 6]);
      ctx.stroke();
      ctx.restore();

      // Outer Stasis Ring
      ctx.save();
      ctx.beginPath();
      ctx.arc(cx, cy, outerOrbit, 0, Math.PI * 2);
      ctx.strokeStyle = active
        ? 'rgba(139, 92, 246, 0.25)'
        : 'rgba(148, 163, 184, 0.1)';
      ctx.lineWidth = 1.25;
      ctx.setLineDash([2, 8]);
      ctx.stroke();
      ctx.restore();

      // Orbit Labels
      ctx.save();
      ctx.font = '600 9px "JetBrains Mono", Consolas, monospace';
      ctx.textAlign = 'center';
      ctx.fillStyle = active ? 'rgba(0, 240, 255, 0.45)' : 'rgba(148, 163, 184, 0.35)';
      ctx.fillText('ACTIVE · PROTECTED ORBIT', cx, cy - innerOrbit - 8);
      ctx.fillStyle = active ? 'rgba(167, 139, 250, 0.5)' : 'rgba(148, 163, 184, 0.3)';
      ctx.fillText('STASIS RING · ECOQOS + TRIMMED', cx, cy - outerOrbit - 8);
      ctx.restore();

      // Partition apps cleanly into Center, Inner Ring, Outer Stasis Ring
      const focusedApp =
        snap.apps.find((a) => a.state === 'focused') ||
        snap.apps.find((a) => a.exe_key === snap.focused_exe) ||
        null;

      const innerApps = snap.apps
        .filter(
          (a) =>
            a.exe_key !== focusedApp?.exe_key &&
            (a.state === 'cooling_down' || a.state === 'protected')
        )
        .slice(0, 12);

      const outerApps = snap.apps
        .filter(
          (a) => a.exe_key !== focusedApp?.exe_key && a.state === 'parked'
        )
        .slice(0, 16);

      const positions: NodePosition[] = [];

      // 3. Animated Energy Reclaim Streams from Parked Outer Ring -> Central Core
      outerApps.forEach((app, idx) => {
        const count = Math.max(1, outerApps.length);
        const angle = (idx / count) * Math.PI * 2 + t * 0.055 + 0.4;
        const x = cx + Math.cos(angle) * outerOrbit;
        const y = cy + Math.sin(angle) * outerOrbit;

        if (active) {
          // Curved energy tether flowing inward
          const ctrlAngle = angle + 0.25;
          const ctrlR = (outerOrbit + coreRadius) * 0.52;
          const cpx = cx + Math.cos(ctrlAngle) * ctrlR;
          const cpy = cy + Math.sin(ctrlAngle) * ctrlR;

          const grad = ctx.createLinearGradient(x, y, cx, cy);
          grad.addColorStop(0, 'rgba(139, 92, 246, 0.08)');
          grad.addColorStop(0.55, 'rgba(16, 185, 129, 0.28)');
          grad.addColorStop(1, 'rgba(0, 240, 255, 0.45)');

          ctx.save();
          ctx.beginPath();
          ctx.moveTo(x, y);
          ctx.quadraticCurveTo(cpx, cpy, cx, cy);
          ctx.strokeStyle = grad;
          ctx.lineWidth = app.reclaimed_bytes > 0 ? 1.5 : 0.9;
          ctx.stroke();

          // Flowing energy particles along the curve (2 per parked node)
          for (let p = 0; p < 2; p++) {
            const u = (t * 0.42 + idx * 0.19 + p * 0.5) % 1;
            const inv = 1 - u;
            const px = inv * inv * x + 2 * inv * u * cpx + u * u * cx;
            const py = inv * inv * y + 2 * inv * u * cpy + u * u * cy;

            ctx.beginPath();
            ctx.arc(px, py, 2.1, 0, Math.PI * 2);
            ctx.fillStyle = u > 0.6 ? '#00F0FF' : '#10B981';
            ctx.shadowColor = u > 0.6 ? '#00F0FF' : '#10B981';
            ctx.shadowBlur = 8;
            ctx.fill();
          }
          ctx.restore();
        }

        positions.push({ app, x, y, radius: 19, ring: 'outer' });
      });

      // 4. Inner Ring Nodes (Active / Cooling Down / Protected)
      innerApps.forEach((app, idx) => {
        const count = Math.max(1, innerApps.length);
        const angle = (idx / count) * Math.PI * 2 - t * 0.085 - Math.PI / 2;
        const x = cx + Math.cos(angle) * innerOrbit;
        const y = cy + Math.sin(angle) * innerOrbit;

        // Subtle gravity tether to core
        ctx.save();
        ctx.beginPath();
        ctx.moveTo(x, y);
        ctx.lineTo(cx, cy);
        ctx.strokeStyle =
          app.state === 'protected'
            ? 'rgba(16, 185, 129, 0.12)'
            : 'rgba(0, 240, 255, 0.11)';
        ctx.lineWidth = 1;
        ctx.stroke();
        ctx.restore();

        positions.push({ app, x, y, radius: 22, ring: 'inner' });
      });

      // 5. Focus Switch Shockwave Pulse
      if (shockwaveRef.current > 0) {
        shockwaveRef.current += 0.025;
        const sw = shockwaveRef.current;
        if (sw >= 1) {
          shockwaveRef.current = 0;
        } else {
          ctx.save();
          ctx.beginPath();
          ctx.arc(cx, cy, coreRadius + sw * (outerOrbit - coreRadius + 30), 0, Math.PI * 2);
          ctx.strokeStyle = `rgba(0, 240, 255, ${(1 - sw) * 0.65})`;
          ctx.lineWidth = 2.5 * (1 - sw);
          ctx.stroke();
          ctx.restore();
        }
      }

      // 6. Central Energy Core (Currently Focused App)
      const pulse = 1 + Math.sin(t * 2.6) * 0.035;
      const coreGlowR = coreRadius * 1.9 * pulse;
      const coreGrad = ctx.createRadialGradient(cx, cy, coreRadius * 0.25, cx, cy, coreGlowR);
      if (active) {
        const isBoosted = focusedApp?.boosted_active || focusedApp?.rule === 'BOOST';
        coreGrad.addColorStop(
          0,
          isBoosted ? 'rgba(139, 92, 246, 0.45)' : 'rgba(0, 240, 255, 0.36)'
        );
        coreGrad.addColorStop(0.5, 'rgba(0, 240, 255, 0.11)');
        coreGrad.addColorStop(1, 'rgba(0, 240, 255, 0)');
      } else {
        coreGrad.addColorStop(0, 'rgba(148, 163, 184, 0.22)');
        coreGrad.addColorStop(1, 'rgba(148, 163, 184, 0)');
      }
      ctx.fillStyle = coreGrad;
      ctx.beginPath();
      ctx.arc(cx, cy, coreGlowR, 0, Math.PI * 2);
      ctx.fill();

      // Rotating segmented reactor arc around core
      ctx.save();
      ctx.translate(cx, cy);
      ctx.rotate(t * (active ? 0.55 : 0.1));
      ctx.strokeStyle = active
        ? focusedApp?.boosted_active
          ? 'rgba(167, 139, 250, 0.85)'
          : 'rgba(0, 240, 255, 0.85)'
        : 'rgba(148, 163, 184, 0.35)';
      ctx.lineWidth = 2.4;
      for (let s = 0; s < 3; s++) {
        ctx.beginPath();
        ctx.arc(0, 0, coreRadius + 7, (s * Math.PI * 2) / 3, (s * Math.PI * 2) / 3 + 1.15);
        ctx.stroke();
      }
      ctx.restore();

      // Solid obsidian core body
      ctx.save();
      ctx.beginPath();
      ctx.arc(cx, cy, coreRadius, 0, Math.PI * 2);
      ctx.fillStyle = 'rgba(7, 11, 20, 0.92)';
      ctx.fill();
      ctx.strokeStyle = active
        ? focusedApp?.boosted_active
          ? '#A78BFA'
          : '#00F0FF'
        : '#475569';
      ctx.lineWidth = 2;
      ctx.shadowColor = active ? '#00F0FF' : 'transparent';
      ctx.shadowBlur = active ? 18 : 0;
      ctx.stroke();
      ctx.restore();

      // Draw Focused App Icon & Info inside Core
      if (focusedApp) {
        positions.push({
          app: focusedApp,
          x: cx,
          y: cy,
          radius: coreRadius,
          ring: 'center',
        });

        const img = imageCacheRef.current.get(focusedApp.exe_key);
        if (img && img.complete && img.naturalWidth > 0) {
          ctx.drawImage(img, cx - 14, cy - 30, 28, 28);
        } else {
          ctx.fillStyle = '#00F0FF';
          ctx.font = '700 14px Inter, sans-serif';
          ctx.textAlign = 'center';
          ctx.fillText(
            cleanAppName(focusedApp.exe_name).slice(0, 2).toUpperCase(),
            cx,
            cy - 12
          );
        }

        ctx.textAlign = 'center';
        ctx.fillStyle = '#F8FAFC';
        ctx.font = '600 11px Inter, sans-serif';
        const label = cleanAppName(focusedApp.exe_name, focusedApp.title);
        ctx.fillText(label.length > 13 ? label.slice(0, 12) + '…' : label, cx, cy + 12);

        ctx.fillStyle = '#00F0FF';
        ctx.font = '600 10px "JetBrains Mono", Consolas, monospace';
        ctx.fillText(formatMB(focusedApp.working_set_bytes), cx, cy + 26);

        if (focusedApp.boosted_active || focusedApp.rule === 'BOOST') {
          ctx.fillStyle = '#C4B5FD';
          ctx.font = '700 8px "JetBrains Mono", Consolas, monospace';
          ctx.fillText('⚡ BOOST', cx, cy + 38);
        } else {
          ctx.fillStyle = 'rgba(148, 163, 184, 0.85)';
          ctx.font = '600 8px "JetBrains Mono", Consolas, monospace';
          ctx.fillText('FOCUSED', cx, cy + 38);
        }
      } else {
        ctx.textAlign = 'center';
        ctx.fillStyle = '#94A3B8';
        ctx.font = '600 11px "JetBrains Mono", Consolas, monospace';
        ctx.fillText('AETHER', cx, cy - 2);
        ctx.font = '500 9px "JetBrains Mono", Consolas, monospace';
        ctx.fillText('AWAITING FOCUS', cx, cy + 14);
      }

      // 7. Render Orbiting Nodes (Inner + Outer)
      for (const node of positions) {
        if (node.ring === 'center') continue;
        const { app, x, y, radius } = node;
        const isHovered = hoveredExeRef.current === app.exe_key;
        const drawR = isHovered ? radius + 3 : radius;

        // Node body
        ctx.save();
        ctx.beginPath();
        ctx.arc(x, y, drawR, 0, Math.PI * 2);
        ctx.fillStyle =
          app.state === 'parked'
            ? 'rgba(13, 17, 28, 0.88)'
            : 'rgba(11, 18, 32, 0.94)';
        ctx.fill();

        let strokeColor = 'rgba(0, 240, 255, 0.55)';
        if (app.state === 'parked') strokeColor = 'rgba(139, 92, 246, 0.72)';
        else if (app.state === 'protected') strokeColor = 'rgba(16, 185, 129, 0.78)';
        else if (app.rule === 'BOOST') strokeColor = 'rgba(245, 158, 11, 0.85)';

        ctx.strokeStyle = isHovered ? '#FFFFFF' : strokeColor;
        ctx.lineWidth = isHovered ? 2.2 : 1.6;
        if (isHovered || app.state === 'protected') {
          ctx.shadowColor = strokeColor;
          ctx.shadowBlur = isHovered ? 16 : 8;
        }
        ctx.stroke();
        ctx.restore();

        // Cooldown progress arc for CoolingDown apps
        if (
          active &&
          app.state === 'cooling_down' &&
          app.cooldown_total_secs > 0
        ) {
          const frac = Math.max(
            0,
            Math.min(1, app.cooldown_remaining_secs / app.cooldown_total_secs)
          );
          ctx.save();
          ctx.beginPath();
          ctx.arc(
            x,
            y,
            drawR + 4,
            -Math.PI / 2,
            -Math.PI / 2 + frac * Math.PI * 2
          );
          ctx.strokeStyle = '#00F0FF';
          ctx.lineWidth = 2;
          ctx.stroke();
          ctx.restore();
        }

        // App icon or monogram
        const img = imageCacheRef.current.get(app.exe_key);
        ctx.save();
        if (app.state === 'parked') ctx.globalAlpha = 0.72;
        if (img && img.complete && img.naturalWidth > 0) {
          ctx.drawImage(img, x - 10, y - 10, 20, 20);
        } else {
          ctx.fillStyle = app.state === 'parked' ? '#C4B5FD' : '#E2E8F0';
          ctx.font = '700 10px Inter, sans-serif';
          ctx.textAlign = 'center';
          ctx.textBaseline = 'middle';
          ctx.fillText(cleanAppName(app.exe_name).slice(0, 2).toUpperCase(), x, y);
        }
        ctx.restore();

        // Tiny label below node
        ctx.save();
        ctx.textAlign = 'center';
        ctx.font = '500 9.5px Inter, sans-serif';
        ctx.fillStyle =
          app.state === 'parked'
            ? 'rgba(196, 181, 253, 0.85)'
            : 'rgba(226, 232, 240, 0.92)';
        const shortName = cleanAppName(app.exe_name);
        ctx.fillText(
          shortName.length > 11 ? shortName.slice(0, 10) + '…' : shortName,
          x,
          y + drawR + 12
        );

        // Live RAM or Reclaimed delta sublabel
        ctx.font = '600 8.5px "JetBrains Mono", Consolas, monospace';
        if (app.state === 'parked' && app.reclaimed_bytes > 0) {
          ctx.fillStyle = '#34D399';
          ctx.fillText(`-${formatMB(app.reclaimed_bytes)}`, x, y + drawR + 22);
        } else if (active && app.state === 'cooling_down' && app.cooldown_remaining_secs > 0) {
          ctx.fillStyle = '#67E8F9';
          ctx.fillText(`${app.cooldown_remaining_secs}s`, x, y + drawR + 22);
        } else {
          ctx.fillStyle = 'rgba(148, 163, 184, 0.78)';
          ctx.fillText(formatMB(app.working_set_bytes), x, y + drawR + 22);
        }
        ctx.restore();
      }

      nodesRef.current = positions;
      ctx.restore();
      rafId = requestAnimationFrame(draw);
    };

    rafId = requestAnimationFrame(draw);
    return () => cancelAnimationFrame(rafId);
  }, []);

  const hitTest = (clientX: number, clientY: number): NodePosition | null => {
    const canvas = canvasRef.current;
    if (!canvas) return null;
    const rect = canvas.getBoundingClientRect();
    const mx = clientX - rect.left;
    const my = clientY - rect.top;

    for (let i = nodesRef.current.length - 1; i >= 0; i--) {
      const n = nodesRef.current[i];
      const dx = mx - n.x;
      const dy = my - n.y;
      if (dx * dx + dy * dy <= (n.radius + 8) * (n.radius + 8)) {
        return n;
      }
    }
    return null;
  };

  const handleMouseMove = (e: React.MouseEvent<HTMLCanvasElement>) => {
    const hit = hitTest(e.clientX, e.clientY);
    if (hit) {
      hoveredExeRef.current = hit.app.exe_key;
      setHoveredApp({ app: hit.app, x: hit.x, y: hit.y });
    } else {
      hoveredExeRef.current = null;
      setHoveredApp(null);
    }
  };

  const handleClick = (e: React.MouseEvent<HTMLCanvasElement>) => {
    const hit = hitTest(e.clientX, e.clientY);
    if (hit) {
      setSelected({ exeKey: hit.app.exe_key, x: hit.x, y: hit.y });
    } else {
      setSelected(null);
    }
  };

  const selectedApp = selected
    ? snapshot.apps.find((a) => a.exe_key === selected.exeKey) || null
    : null;

  return (
    <div
      ref={containerRef}
      className="relative flex-1 min-h-[280px] w-full overflow-hidden rounded-2xl glass-panel"
    >
      {/* Ambient Legend */}
      <div className="absolute top-3 left-3.5 z-10 flex flex-wrap items-center gap-3 pointer-events-none">
        <div className="flex items-center gap-1.5 text-[10px] font-mono-tech text-cyan-300/90">
          <span className="w-2 h-2 rounded-full bg-cyan-400 shadow-[0_0_8px_#00F0FF]" />
          <span>CORE FOCUS</span>
        </div>
        <div className="flex items-center gap-1.5 text-[10px] font-mono-tech text-emerald-300/90">
          <span className="w-2 h-2 rounded-full bg-emerald-400 shadow-[0_0_8px_#10B981]" />
          <span>PROTECTED</span>
        </div>
        <div className="flex items-center gap-1.5 text-[10px] font-mono-tech text-violet-300/90">
          <span className="w-2 h-2 rounded-full bg-violet-400 shadow-[0_0_8px_#8B5CF6]" />
          <span>STASIS (ECOQOS)</span>
        </div>
      </div>

      {/* Click hint */}
      <div className="absolute bottom-3 left-3.5 z-10 text-[10px] font-mono-tech text-slate-400/80 pointer-events-none">
        Click any orbiting node to set BOOST · AUTO · PROTECT
      </div>

      {!snapshot.enabled && (
        <div className="absolute top-3 right-3.5 z-10 px-2.5 py-1 rounded-full bg-slate-900/90 border border-slate-600/60 text-[10px] font-mono-tech tracking-wider text-slate-300">
          CORE STANDBY — ALL PROCESSES RESTORED
        </div>
      )}

      <canvas
        ref={canvasRef}
        onMouseMove={handleMouseMove}
        onMouseLeave={() => {
          hoveredExeRef.current = null;
          setHoveredApp(null);
        }}
        onClick={handleClick}
        className={`w-full h-full block ${hoveredApp ? 'cursor-pointer' : 'cursor-default'}`}
      />

      {/* Lightweight Hover Tooltip */}
      {hoveredApp && !selectedApp && (
        <div
          style={{
            left: Math.min(
              Math.max(12, hoveredApp.x + 18),
              (containerRef.current?.clientWidth ?? 500) - 210
            ),
            top: Math.max(12, hoveredApp.y - 46),
          }}
          className="absolute z-20 pointer-events-none px-3 py-2 rounded-xl bg-slate-950/92 border border-cyan-400/30 shadow-xl backdrop-blur-md w-[195px]"
        >
          <div className="text-xs font-semibold text-white truncate">
            {cleanAppName(hoveredApp.app.exe_name, hoveredApp.app.title)}
          </div>
          <div className="text-[10px] font-mono-tech text-slate-400 truncate">
            {hoveredApp.app.exe_name} · {hoveredApp.app.pid_count} PID
            {hoveredApp.app.pid_count > 1 ? 's' : ''}
          </div>
          <div className="mt-1 flex items-center justify-between text-[10px] font-mono-tech">
            <span className="text-cyan-300">
              {formatMB(hoveredApp.app.working_set_bytes)}
            </span>
            {hoveredApp.app.reclaimed_bytes > 0 ? (
              <span className="text-emerald-300">
                -{formatMB(hoveredApp.app.reclaimed_bytes)} freed
              </span>
            ) : (
              <span className="text-slate-400 uppercase">
                {hoveredApp.app.rule}
              </span>
            )}
          </div>
        </div>
      )}

      {/* Interactive 3-State Rule Glass Popover */}
      {selected && selectedApp && (
        <div
          style={{
            left: Math.min(
              Math.max(14, selected.x - 125),
              (containerRef.current?.clientWidth ?? 500) - 270
            ),
            top: Math.min(
              Math.max(14, selected.y - 80),
              (containerRef.current?.clientHeight ?? 360) - 185
            ),
          }}
          className="absolute z-30 w-[256px] rounded-2xl glass-panel-violet p-3.5 text-slate-100"
        >
          <div className="flex items-start justify-between gap-2">
            <div className="min-w-0">
              <div className="text-xs font-bold text-white truncate">
                {cleanAppName(selectedApp.exe_name, selectedApp.title)}
              </div>
              <div className="text-[10px] font-mono-tech text-slate-400 truncate">
                {selectedApp.exe_name} · {selectedApp.pid_count} proc ·{' '}
                {selectedApp.priority_label}
              </div>
            </div>
            <button
              onClick={() => setSelected(null)}
              className="p-1 rounded-md text-slate-400 hover:text-white hover:bg-white/10 cursor-pointer"
            >
              <X className="w-3.5 h-3.5" />
            </button>
          </div>

          <div className="mt-2.5 flex items-center justify-between text-[11px] font-mono-tech bg-slate-950/60 rounded-lg px-2.5 py-1.5 border border-white/5">
            <span className="text-cyan-300">
              RAM: {formatMB(selectedApp.working_set_bytes)}
            </span>
            {selectedApp.reclaimed_bytes > 0 ? (
              <span className="text-emerald-300">
                -{formatMB(selectedApp.reclaimed_bytes)}
              </span>
            ) : (
              <span className="text-slate-400">
                {selectedApp.eco_qos_active
                  ? 'EcoQoS ON'
                  : selectedApp.protection_label}
              </span>
            )}
          </div>

          {/* 3-State Rule Selector: BOOST | AUTO | PROTECT */}
          <div className="mt-3">
            <div className="text-[9px] uppercase tracking-[0.14em] text-slate-400 mb-1.5">
              Gravity Rule {selectedApp.hard_locked && '(OS Locked)'}
            </div>
            <div className="grid grid-cols-3 gap-1.5">
              {(
                [
                  {
                    rule: 'BOOST' as AppRule,
                    label: 'BOOST',
                    icon: Flame,
                    activeCls:
                      'bg-amber-500/20 border-amber-400/70 text-amber-200',
                  },
                  {
                    rule: 'AUTO' as AppRule,
                    label: 'AUTO',
                    icon: Sparkles,
                    activeCls:
                      'bg-cyan-500/20 border-cyan-400/70 text-cyan-200',
                  },
                  {
                    rule: 'PROTECT' as AppRule,
                    label: 'PROTECT',
                    icon: Shield,
                    activeCls:
                      'bg-emerald-500/20 border-emerald-400/70 text-emerald-200',
                  },
                ] as const
              ).map(({ rule, label, icon: Icon, activeCls }) => {
                const isActive = selectedApp.rule === rule;
                const disabled = selectedApp.hard_locked && rule !== 'PROTECT';
                return (
                  <button
                    key={rule}
                    disabled={disabled}
                    onClick={() => onSetRule(selectedApp.exe_name, rule)}
                    className={`flex items-center justify-center gap-1 py-1.5 rounded-lg text-[10px] font-bold tracking-wider border transition-all ${
                      isActive
                        ? activeCls
                        : 'bg-slate-900/70 border-slate-700/60 text-slate-400 hover:text-white hover:border-slate-500'
                    } ${disabled ? 'opacity-35 cursor-not-allowed' : 'cursor-pointer'}`}
                  >
                    <Icon className="w-3 h-3" />
                    <span>{label}</span>
                  </button>
                );
              })}
            </div>
          </div>

          {/* Manual Instant Park / Restore */}
          {!selectedApp.hard_locked && (
            <div className="mt-2.5 flex gap-1.5">
              {selectedApp.state === 'parked' ? (
                <button
                  onClick={() => onManualRestore(selectedApp.exe_key)}
                  className="w-full py-1.5 rounded-lg bg-cyan-500/15 hover:bg-cyan-500/25 border border-cyan-400/35 text-cyan-200 text-[11px] font-medium flex items-center justify-center gap-1.5 transition-colors cursor-pointer"
                >
                  <RotateCcw className="w-3.5 h-3.5" />
                  <span>Restore Now</span>
                </button>
              ) : (
                <button
                  onClick={() => onManualPark(selectedApp.exe_key)}
                  className="w-full py-1.5 rounded-lg bg-violet-500/15 hover:bg-violet-500/25 border border-violet-400/35 text-violet-200 text-[11px] font-medium flex items-center justify-center gap-1.5 transition-colors cursor-pointer"
                >
                  <Snowflake className="w-3.5 h-3.5" />
                  <span>Park & Trim Now</span>
                </button>
              )}
            </div>
          )}
        </div>
      )}
    </div>
  );
};

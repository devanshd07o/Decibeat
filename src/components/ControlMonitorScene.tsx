import { useEffect, useState } from "react";
import { LockIcon } from "./Icons";

/**
 * Lightweight pure-SVG + CSS 3D-looking desktop monitor scene.
 * Splits the orbit into back/front layers so it passes behind and in front of the display.
 * Pauses animation when the document is hidden and respects prefers-reduced-motion.
 */
const levels = [3, 5, 8, 4, 10, 17, 11, 22, 15, 7, 12, 19, 10, 6, 9, 5, 3];

export function ControlMonitorScene({ waiting }: { waiting: boolean }) {
  const [hidden, setHidden] = useState(() =>
    typeof document !== "undefined" ? document.visibilityState === "hidden" : false,
  );

  useEffect(() => {
    const onVis = () => setHidden(document.visibilityState === "hidden");
    document.addEventListener("visibilitychange", onVis);
    return () => document.removeEventListener("visibilitychange", onVis);
  }, []);

  return (
    <div
      className="cm-scene"
      data-waiting={waiting}
      data-paused={hidden ? "true" : "false"}
      aria-hidden="true"
    >
      {/* Back orbital arc (passes behind monitor) */}
      <svg className="cm-orbit cm-orbit--back" viewBox="0 0 220 124" fill="none">
        <path
          d="M 18 68 C 18 28, 70 10, 128 20 C 176 28, 206 44, 202 66"
          stroke="#a8fff0" opacity=".45"
          strokeWidth="1.6"
          strokeLinecap="round"
        />
        <g className="cm-orbit-dot-wrap cm-orbit-dot-wrap--back">
          <circle cx="152" cy="24" r="4" fill="#d5fff2" opacity="0.72" />
        </g>
      </svg>

      {/* Extruded 3D-looking desktop computer (floats and gently tilts) */}
      <div className="cm-rig">
        <svg className="cm-monitor" viewBox="0 0 120 108" fill="none">
          <defs>
            <linearGradient id="cm-edge" x2="0" y2="1">
              <stop stopColor="#b8fff4" /><stop offset=".09" stopColor="#4ea8a5" />
              <stop offset=".25" stopColor="#22585e" /><stop offset=".87" stopColor="#17393f" />
              <stop offset=".94" stopColor="#458488" /><stop offset="1" stopColor="#102e34" />
            </linearGradient>
            <linearGradient id="cm-shell" x2=".6" y2="1">
              <stop stopColor="#c4fff2" /><stop offset=".17" stopColor="#68d4c6" />
              <stop offset=".6" stopColor="#199990" /><stop offset="1" stopColor="#08615f" />
            </linearGradient>
            <linearGradient id="cm-screen" x2=".45" y2="1">
              <stop stopColor="#0a202b" /><stop offset=".65" stopColor="#103746" />
              <stop offset="1" stopColor="#175859" />
            </linearGradient>
            <linearGradient id="cm-reflection" x2="1" y2=".45">
              <stop stopColor="#d7fffe" stopOpacity=".24" /><stop offset="1" stopColor="white" stopOpacity="0" />
            </linearGradient>
            <linearGradient id="cm-stand">
              <stop stopColor="#558e91" /><stop offset=".25" stopColor="#baeae1" />
              <stop offset=".61" stopColor="#6ca9a8" /><stop offset="1" stopColor="#244e53" />
            </linearGradient>
          </defs>
          <ellipse cx="61" cy="94" rx="24" ry="5.8" fill="url(#cm-edge)" />
          <ellipse cx="61" cy="92" rx="24" ry="5.5" fill="url(#cm-stand)" stroke="#a2e0d5" strokeWidth=".45" />
          <path d="M53 69h17l1 18q0 4 5 5q-12 4-29 0q5-2 5-6Z" fill="url(#cm-stand)" />
          <path d="M53 72h17v10l-17 3Z" fill="#072c38" opacity=".35" />
          <g transform="translate(-2 6) skewY(-6)">
            <rect x="16" y="13" width="94" height="64" rx="10" fill="url(#cm-edge)" stroke="#86cfca" strokeWidth=".45"/>
            <rect x="11" y="11" width="94" height="64" rx="10" fill="url(#cm-shell)" stroke="#a2f1e2" strokeWidth=".7"/>
            <rect x="15" y="15" width="86" height="52" rx="7" fill="url(#cm-screen)" stroke="#104247" strokeWidth=".95"/>
            <circle cx="58" cy="13.2" r=".86" fill="#144a54" />
            <path d="M22 15.6H73L43 66H22q-6.4 0-6.4-6V22q0-6.4 6.4-6.4" fill="url(#cm-reflection)" />
            <g fill="#c1fff5" opacity=".68">
              <circle cx="22" cy="21.5" r="1" /><circle cx="26" cy="21.5" r="1"/><circle cx="30" cy="21.5" r="1"/>
            </g>
            <path d="M21 41h74" stroke="#83daca" strokeDasharray=".5 2" opacity=".5"/>
            <g className="cm-screen-wave">
              {levels.map((height, index) => (
                <rect key={index} x={28.75 + index * 3.5} y={41 - height / 2}
                  width="2.4" height={height} rx="1.2"
                  fill={index % 4 === 3 ? "#effff7" : "#7df8da"}
                  style={{ animationDelay: (-index * .22) + "s" }} />
              ))}
            </g>
            <rect x="49" y="59" width="18" height="1" rx=".5" fill="#9ce7da" opacity=".4"/>
            <circle cx="58" cy="71" r="1.35" fill="#abffe8" />
          </g>
          <path d="M88 47l14 12-8 .3-4.5 7Z" fill="#effff8" stroke="#18464a" strokeWidth=".8" strokeLinejoin="round" />
        </svg>
      </div>

      {/* Front orbital arc (passes in front of monitor) */}
      <svg className="cm-orbit cm-orbit--front" viewBox="0 0 220 124" fill="none">
        <path
          d="M 202 66 C 198 94, 146 112, 86 104 C 42 98, 18 84, 18 68"
          stroke="#8bf2de" opacity=".8"
          strokeWidth="1.2"
          strokeLinecap="round"
        />
        <g className="cm-orbit-dot-wrap cm-orbit-dot-wrap--front">
          <circle cx="64" cy="100" r="4.5" fill="#acffeb" />
          <circle cx="64" cy="100" r="8" fill="#a2fff2" opacity=".23" />
        </g>
      </svg>
      <span className="cm-lock-badge"><LockIcon /></span>
    </div>
  );
}

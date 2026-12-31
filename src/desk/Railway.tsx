import { memo } from 'react'

// The train and the viaduct share a baseline at y=134. The scene is drawn
// once, without an animation loop, additional assets or canvas work.
export const Railway = memo(function Railway() {
  return (
    <svg
      className="railway"
      viewBox="0 0 700 186"
      fill="none"
      aria-hidden="true"
    >
      <defs>
        <linearGradient id="sky" x2="0" y2="1">
          <stop stopColor="var(--sky)" />
          <stop offset=".61" stopColor="var(--haze)" />
          <stop offset="1" stopColor="var(--water)" />
        </linearGradient>
        <linearGradient id="water" x2=".12" y2="1">
          <stop stopColor="var(--haze)" />
          <stop offset="1" stopColor="var(--water)" />
        </linearGradient>
        <radialGradient id="aura">
          <stop stopColor="var(--sun)" stopOpacity=".92" />
          <stop offset="1" stopColor="var(--sun)" stopOpacity="0" />
        </radialGradient>
        <path
          id="pine"
          d="M0 0l-2 7h1l-3 6h2l-4 7h2l-4 7H8l-4-7h2l-4-7h2L1 7h1Z"
        />
        <pattern
          id="arch"
          patternUnits="userSpaceOnUse"
          width="48"
          height="46"
          y="137"
        >
          <path
            fill="var(--bridge)"
            d="M0 0h48v46h-4V27a20 20 0 0 0-40 0v19H0Z"
          />
          <path
            fill="var(--bank)"
            d="M4 46V27a20 20 0 0 1 40 0v19h-2V28a19 19 0 0 0-38 0Z"
          />
          <path
            stroke="var(--ridge)"
            strokeWidth="1"
            d="M0 4h48M0 26h5M43 26h5"
          />
        </pattern>
        <g id="coach">
          <rect x="2" y="-1" width="70" height="3" rx="1.5" fill="#22344a" />
          <path fill="#293850" d="M5-2h15v3H5zm48 0h15v3H53zM1 15h72v3H1z" />
          <rect width="74" height="16" rx="2" fill="#d64b36" />
          <path d="M0 3h74v8H0Z" fill="#ffe6bd" />
          <path stroke="#f79456" d="M1 13.5h72" />
          {[3, 11, 18, 25, 32, 40, 47, 54, 61, 68].map((x) => (
            <rect
              key={x}
              x={x}
              y="4"
              width="5"
              height="6"
              rx=".7"
              fill={x % 3 === 0 ? '#ffbe62' : 'var(--window)'}
            />
          ))}
          <path
            stroke="#883236"
            strokeWidth=".8"
            d="M9 3v12M31 3v12M38 3v12M67 3v12"
          />
        </g>
      </defs>
      <rect width="700" height="186" fill="url(#sky)" />
      <g className="night-stars" fill="#fffadd">
        {Array.from({ length: 65 }, (_, i) => (
          <circle
            key={i}
            cx={190 + ((i * 197) % 510)}
            cy={3 + ((i * i * 13 + 29 * i) % 82)}
            r={i % 5 === 0 ? 1 : 0.55}
          />
        ))}
        <path d="m410 22 1 3 3 1-3 1-1 3-1-3-3-1 3-1Z M605 13l1 2 2 1-2 1-1 2-1-2-2-1 2-1Z" />
      </g>
      <circle cx="442" cy="60" r="103" fill="url(#aura)" opacity=".63" />
      <circle cx="442" cy="60" r="25" fill="var(--sun)" />
      <g fill="var(--cloud)" opacity=".72">
        <path d="M251 44q23-5 34-4 6-8 25-6 23-15 53 1l43 4-38 2 8 3Z M301 48h47l-10 2h-62Z" />
        <path d="M490 28q25-6 42-4 14-11 44-2l24 4Z M401 70l36-4 50 5Z M269 65l52-4 31 5Z" />
      </g>
      <path
        fill="var(--far)"
        d="M0 105 170 66 220 91 308 52 343 68 367 64 423 90 447 81 476 86 513 61 522 63 559 35 566 40 574 39 603 60 610 59 648 79 700 51V143H0Z"
      />
      <path
        fill="var(--ridge)"
        d="m559 35 7 5 8-1 29 21 7-1 37 20-25 34-83-9 19-16-11-8 20-4-14-17 8-9ZM308 52l32 17 26-5 66 34-61 21-44-34 10-3Z"
      />
      <path
        fill="var(--snow)"
        d="m494 75 19-14 9 2 37-28 7 5 8-1 29 21 7-1 22 14-24-11-5 3-15-8 5 7-22-16 9 14-16-12 2 9-8-10-9 15 2-11-18 17 4-10-19 13 3-6-8-1ZM287 64l21-12 32 17-23-8 3 4-11-6-9 8 2-6Z"
      />
      <path
        fill="var(--ridge)"
        d="M140 107 230 79l21 7 15-4 43 20 19-6 24 4 46-19 16 4 42 22 48-7 48-26 31 15 17-4 62-26 38 6v80H140Z"
      />
      <path
        fill="var(--cloud)"
        opacity=".48"
        d="M258 111q41-14 98-6l93-2-46 8Z M413 98l61-7 45 4 42-2 64 5Z"
      />
      <path
        fill="var(--bank)"
        d="M138 77q65-10 120 23l28 2 82 24 65 2 82-10 55-18 51-6 79-43v92H138Z"
      />
      <path fill="url(#water)" d="M140 128H700V186H140Z" />
      <path
        fill="var(--sun)"
        opacity=".7"
        d="m457 130 23 1-43 3h28l27 3-64 2 35 2-24 2 44 1-20 3 45 2-76 1 38 4-55 4 84-1-37 5 39 4-96 2 68 3-38 3 50 4-23 2-62-2 20-6-51-3 28-6-17-4 36-6-29-3 36-6-18-3 45-7-27-2Z"
      />
      <path
        stroke="var(--snow)"
        strokeLinecap="round"
        d="M326 150h57m-26 9h33m109 1h38m-15 11h65m-109 9h26m-186-4h51m35-13h42"
      />
      <g
        className="day-birds"
        stroke="var(--bridge)"
        strokeWidth="1.4"
        strokeLinecap="round"
      >
        <path d="M362 57q7-2 11 3 4-8 11-8m-1 12q4-1 6 2 3-5 7-5m-48-11q5 0 7 3 3-5 7-5" />
      </g>
      <path fill="url(#arch)" d="M259 137h441v50H259Z" />
      <path stroke="var(--bridge)" strokeWidth="5" d="M250 136h450" />
      <path stroke="var(--ridge)" d="M250 135h450" />
      <g stroke="var(--bridge)">
        <path
          strokeWidth=".8"
          d="M248 92Q285 106 339 95Q401 109 467 95Q537 106 595 95Q656 109 723 95M240 106H700"
        />
        {[339, 467, 595].map((x) => (
          <path
            key={x}
            strokeWidth="1.6"
            d={'M' + x + ' 134V92m0 14 10-6h-10'}
          />
        ))}
      </g>
      <g transform="translate(-23 0)">
        <g className="coaches">
          <path
            stroke="#344053"
            strokeWidth="1.6"
            d="M432 115l7-4-8-5h12M513 115l7-4-8-5h12"
          />
          {[396, 472, 548].map((x) => (
            <use key={x} href="#coach" x={x} y="116" />
          ))}
          <path fill="#ab3933" d="M621 116h4l4 9v7h-8Z" />
          <path fill="#ffe4a5" d="M623 119h2l2 5h-4Z" />
          <circle cx="627" cy="129" r="1.6" fill="#fffbd6" />
        </g>
      </g>
      <g fill="var(--bank)">
        <path d="M0 143 176 111 276 120 366 162 399 170H0ZM700 113 670 120 607 160 551 177H700Z" />
        {Array.from({ length: 26 }, (_, i) => (
          <use
            key={i}
            href="#pine"
            transform={
              'translate(' +
              (580 + i * 5) +
              ' ' +
              (146 - i * 2.6 - (i % 4) * 2) +
              ') scale(' +
              (0.8 + (i % 4) * 0.17) +
              ')'
            }
          />
        ))}
      </g>
      <g fill="var(--bridge)">
        <path d="M0 96 196 102 291 146 338 156 400 186H0ZM700 124l-44 20-86 42h130Z" />
        {[34, 18, 49, 31, 57, 27, 65, 42, 70, 93, 52, 113, 86].map((h, i) => (
          <use
            key={i}
            href="#pine"
            transform={
              'translate(' +
              (580 + i * 10) +
              ' ' +
              (190 - h - i * 3.1) +
              ') scale(' +
              h / 26 +
              ')'
            }
          />
        ))}
        {[54, 25, 42, 17, 37, 20, 25, 13].map((h, i) => (
          <use
            key={i}
            href="#pine"
            transform={
              'translate(' +
              (260 + i * 15) +
              ' ' +
              (140 + i * 5 - h) +
              ') scale(' +
              h / 25 +
              ')'
            }
          />
        ))}
      </g>
    </svg>
  )
})

// Text whose width is reserved for its bold form, so weight changes on
// selection never shift the layout.
export function Stable({ text }: { text: string }) {
  return (
    <span className="stable">
      <span>{text}</span>
      <span className="stable-ghost" aria-hidden="true">
        {text}
      </span>
    </span>
  );
}

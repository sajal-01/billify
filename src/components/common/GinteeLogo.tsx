export function GinteeLogo({ filled = false }: { filled?: boolean }) {
  const variant = filled ? "bg" : "nobg";
  return (
    <span
      className="pointer-events-none mx-auto flex h-7 w-24 items-center justify-center"
      role="img"
      aria-label="Gintee"
    >
      <img
        className="h-full w-full object-contain dark:hidden"
        alt=""
        src={`/logo/gintee-light-${variant}.png`}
      />
      <img
        className="hidden h-full w-full object-contain dark:block"
        alt=""
        src={`/logo/gintee-dark-${variant}.png`}
      />
    </span>
  );
}

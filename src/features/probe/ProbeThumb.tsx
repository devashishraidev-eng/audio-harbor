export function ProbeThumb({
  thumbnail,
  title,
}: {
  thumbnail?: string | null
  title: string
}) {
  if (thumbnail) {
    return (
      <img
        className="h-[180px] w-full flex-none rounded-[10px] bg-panel-2 object-cover md:h-[126px] md:w-[168px]"
        src={thumbnail}
        alt={`Cover for ${title}`}
        loading="lazy"
        decoding="async"
        referrerPolicy="no-referrer"
      />
    )
  }

  return (
    <div
      className="grid h-[180px] w-full flex-none place-items-center rounded-[10px] bg-panel-2 text-4xl text-faint md:h-[126px] md:w-[168px]"
      aria-hidden="true"
    >
      ♪
    </div>
  )
}

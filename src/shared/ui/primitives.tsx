import { forwardRef } from 'react'
import type {
  AnchorHTMLAttributes,
  ButtonHTMLAttributes,
  InputHTMLAttributes,
  ReactNode,
} from 'react'
import {
  button,
  buttonDanger,
  buttonGhost,
  buttonPrimary,
  inputBase,
  inputLg,
  inputMd,
  sizeMd,
  sizeSm,
} from './classes'

type Variant = 'default' | 'primary' | 'ghost' | 'danger'
type Size = 'md' | 'sm'

const variants: Record<Variant, string> = {
  default: button,
  primary: buttonPrimary,
  ghost: buttonGhost,
  danger: buttonDanger,
}

const sizes: Record<Size, string> = {
  md: sizeMd,
  sm: sizeSm,
}

type ButtonProps = ButtonHTMLAttributes<HTMLButtonElement> & {
  variant?: Variant
  size?: Size
}

export function Button({
  variant = 'default',
  size = 'md',
  type = 'button',
  className = '',
  ...props
}: ButtonProps) {
  return (
    <button
      type={type}
      className={`${variants[variant]} ${sizes[size]} ${className}`}
      {...props}
    />
  )
}

type LinkProps = AnchorHTMLAttributes<HTMLAnchorElement> & {
  variant?: Variant
  size?: Size
}

export function ButtonLink({
  variant = 'ghost',
  size = 'sm',
  className = '',
  ...props
}: LinkProps) {
  return (
    <a
      className={`${variants[variant]} ${sizes[size]} ${className}`}
      {...props}
    />
  )
}

type TextInputProps = Omit<
  InputHTMLAttributes<HTMLInputElement>,
  'size'
> & {
  size?: 'md' | 'lg'
}

export const TextInput = forwardRef<HTMLInputElement, TextInputProps>(
  function TextInput({ className = '', size = 'md', ...props }, ref) {
    return (
      <input
        ref={ref}
        className={`${inputBase} ${size === 'lg' ? inputLg : inputMd} ${className}`}
        {...props}
      />
    )
  },
)

export function Chip({
  children,
  tone = 'muted',
}: {
  children: ReactNode
  tone?: 'muted' | 'accent'
}) {
  const style =
    tone === 'accent'
      ? 'border-amber/40 bg-amber-soft text-amber'
      : 'border-line bg-ink-soft text-muted'
  return (
    <span
      className={`inline-flex items-center rounded-full border px-2.5 py-[3px] text-xs ${style}`}
    >
      {children}
    </span>
  )
}

export function Panel({
  title,
  aside,
  ariaLabel,
  children,
}: {
  title: string
  aside?: ReactNode
  ariaLabel: string
  children: ReactNode
}) {
  return (
    <section
      className="overflow-hidden rounded-card border border-line bg-ink-soft"
      aria-label={ariaLabel}
    >
      <div className="flex flex-wrap items-baseline justify-between gap-2 border-b border-line px-4 py-3">
        <h2 className="text-[13px] font-semibold uppercase tracking-[0.08em] text-muted">
          {title}
        </h2>
        {aside ? <span className="text-xs text-faint">{aside}</span> : null}
      </div>
      {children}
    </section>
  )
}

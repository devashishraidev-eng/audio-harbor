export interface Plan {
  id: 'week' | 'month' | 'year' | 'lifetime'
  name: string
  priceInr: number
  length: string
  /**
   * Live Dodo checkout link:
   * https://checkout.dodopayments.com/buy/pdt_...?quantity=1
   */
  checkoutUrl: string
}

export const PLANS: Plan[] = [
  {
    id: 'week',
    name: 'AudioHarbor Week Pass',
    priceInr: 399,
    length: '1 week',
    checkoutUrl:
      'https://checkout.dodopayments.com/buy/pdt_0NuINuD4x3dcbErOZnqCX?quantity=1',
  },
  {
    id: 'month',
    name: 'AudioHarbor Month Pass',
    priceInr: 699,
    length: '1 month',
    checkoutUrl:
      'https://checkout.dodopayments.com/buy/pdt_0NuIOVN3dyulY2Fa0lY9H?quantity=1',
  },
  {
    id: 'year',
    name: 'AudioHarbor Year Pass',
    priceInr: 1499,
    length: '1 year',
    checkoutUrl:
      'https://checkout.dodopayments.com/buy/pdt_0NuIP8lbZNrZYVHyw5l5F?quantity=1',
  },
  {
    id: 'lifetime',
    name: 'AudioHarbor Lifetime',
    priceInr: 2899,
    length: 'no expiration',
    checkoutUrl:
      'https://checkout.dodopayments.com/buy/pdt_0NuIPhP1CgenuJ5zLDbBa?quantity=1',
  },
]

export function formatInr(value: number): string {
  return `₹${value.toLocaleString('en-IN')}`
}

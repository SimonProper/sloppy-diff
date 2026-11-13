import { formatPrice } from './format';

export function describe(items: Item[]) {
	return `${items.length} items, ${formatPrice(subtotal(items))}`;
}

export interface Item {
	id: string;
	price: number;
	quantity: number;
}

export function subtotal(items: Item[]): number {
	return items.reduce((total, item) => total + item.price * item.quantity, 0);
}

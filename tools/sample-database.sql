-- Bismillah
--
-- sample-database.sql - Ozden DB
-- The sample database of the app: Try a sample makes it (core/src/sqlite.rs builds this file in), and a release has it
-- as sample-shop.sqlite (build.yml). A small shop to look around in, made for a person who sees the app for the first
-- time: no test tables (those are in sample-shop-sqlite.sql). Run on a new, empty file.
-- - customers: 600 rows (more than a page), a few without an e-mail, a date, yes / no, money, a JSON, a photo.
-- - products, orders, order_items: the links between them (foreign keys), allowed words (CHECK), a long text.
-- - order_totals: a view (the total of each order).
--
-- Started Date: December 2026
-- Webpage: https://bug7a.github.io/
--
-- Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
-- Licensed under the Apache License, Version 2.0
-- SPDX-License-Identifier: Apache-2.0

PRAGMA foreign_keys = ON;

CREATE TABLE customers (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    email TEXT NULL,
    city TEXT NOT NULL,
    joined_on DATE NOT NULL,
    is_member BOOLEAN NOT NULL DEFAULT 0,
    balance NUMERIC(10, 2) NOT NULL DEFAULT 0,
    preferences JSON NULL,
    photo BLOB NULL
);

CREATE INDEX customers_city ON customers (city);

-- WHY json_extract: SQLite has no arrays; the n-th word of a JSON list
INSERT INTO customers (name, email, city, joined_on, is_member, balance, preferences, photo)
WITH RECURSIVE seq (n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM seq WHERE n < 600),
photos (k, picture) AS (VALUES
    (0, X'89504E470D0A1A0A0000000D49484452000000280000002808060000008CFEB86D000000A24944415478DAEDD9C10D80200C05D0EEE560DE1DCC937BE102A4054AEDFFB1249C7D2909B45F11E73AEFD6B42D5F2F0B9406F6C242A1DA878EEB5177287215358BDD865B858D4061706E6434CC824E01A3713D2454F5A6AA98851B4666E2CCA3CEAE9E5945049C5AC5027A8048B82EB280052C60017F7617D653170E846CB7E01B568A961F7E68A2183B290677F8E883223CA288DF28024C9A08982244CFFA0DF102C00A4EE4206920270000000049454E44AE426082'),
    (1, X'89504E470D0A1A0A0000000D49484452000000280000002808060000008CFEB86D000000A44944415478DAEDD9D10D80200C045026721D7770153F1DCAB17401D2524AED5D2C09DFBE9404DAB335E73AEEEB9176FB7A69A034B017160A953EB49DBBB84391B3282B76196E16360285C1B991D1300D6A0246E37A48A8EA99AA98851B4666E2D4A3CEAE9E5A45049C58C5027A8048B82EB280052C60017F7617D653170E846CB7E01B568A961F7E68A2183B290677F8E883223CA288DF28024C9A08982244CFFA0DF10264EB2236AA71841A0000000049454E44AE426082'),
    (2, X'89504E470D0A1A0A0000000D49484452000000280000002808060000008CFEB86D000000A24944415478DAEDD9D10D80200C04D00EE5607E3A98B3B80E2E405AA0D4DEC592F0ED4B49A03D459CABDD67D3B67CBD2C501AD80B0B856A1F7AAE43DDA1C855D42C761B6E15360285C1B991D1300B3A058CC6F59050D59BAA62166E189989338F3ABB7A661511706A150BE80122E1BAC80216B08005FCD95D584F5D3810B2DD826F58295A7EF8A18962ECA418DCE1A30F8AF088227EA308306922608A103DEB37C40B1C753B14503CD3270000000049454E44AE426082'))
SELECT
    json_extract('["Ayşe", "John", "Elif", "Marco", "Zeynep", "Lena", "Mehmet", "Sofia", "Can", "Emma", "Deniz", "Omar"]', '$[' || (n % 12) || ']')
        || ' ' ||
        json_extract('["Yılmaz", "Smith", "Kaya", "Rossi", "Demir", "Fischer", "Öztürk", "García", "Arslan", "Novak"]', '$[' || ((n / 12) % 10) || ']'),
    CASE WHEN n % 11 = 0 THEN NULL ELSE 'customer' || n || '@example.com' END,
    json_extract('["İstanbul", "Ankara", "İzmir", "London", "Rome", "Berlin", "Madrid", "Lisbon", "Antalya", "Vienna"]', '$[' || (n % 10) || ']'),
    date('2025-01-01', '+' || (n * 7 % 700) || ' days'),
    n % 3 = 0,
    (n * 1913 % 90000) / 100.0,
    CASE WHEN n % 4 = 0 THEN json_object('language', json_extract('["tr", "en", "de"]', '$[' || (n % 3) || ']'), 'newsletter', json(CASE WHEN n % 8 = 0 THEN 'true' ELSE 'false' END)) END,
    CASE WHEN n % 25 = 1 THEN (SELECT picture FROM photos WHERE k = n % 3) END
FROM seq;

CREATE TABLE products (
    id INTEGER PRIMARY KEY,
    sku TEXT NOT NULL,
    name TEXT NOT NULL,
    category TEXT NOT NULL CHECK (category IN ('book', 'music', 'game', 'tool')),
    price NUMERIC(10, 2) NOT NULL,
    stock INTEGER NOT NULL DEFAULT 0 CHECK (stock >= 0),
    description TEXT NULL
);

CREATE UNIQUE INDEX products_sku ON products (sku);

INSERT INTO products (sku, name, category, price, stock, description)
WITH RECURSIVE seq (n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM seq WHERE n < 40)
SELECT
    'P-' || printf('%04d', n),
    json_extract('["The book of", "Songs of", "A game of", "A tool for"]', '$[' || (n % 4) || ']') || ' '
        || json_extract('["stars", "rivers", "kings", "robots", "gardens", "ships", "clocks", "maps", "islands", "bridges"]', '$[' || (n % 10) || ']'),
    json_extract('["book", "music", "game", "tool"]', '$[' || (n % 4) || ']'),
    (499 + n * 730 % 9000) / 100.0,
    (n * 13) % 120,
    CASE WHEN n % 3 = 0 THEN NULL ELSE 'A short description of product ' || n || '.' || char(10) || 'Its second line.' END
FROM seq;

CREATE TABLE orders (
    id INTEGER PRIMARY KEY,
    customer_id INTEGER NOT NULL REFERENCES customers (id),
    ordered_at DATETIME NOT NULL,
    status TEXT NOT NULL DEFAULT 'new' CHECK (status IN ('new', 'paid', 'shipped', 'cancelled')),
    note TEXT NULL
);

CREATE INDEX orders_customer_id ON orders (customer_id);

INSERT INTO orders (customer_id, ordered_at, status, note)
WITH RECURSIVE seq (n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM seq WHERE n < 1200)
SELECT
    1 + (n * 7) % 600,
    datetime('2026-01-01 09:00:00', '+' || (n * 397) || ' minutes'),
    json_extract('["new", "paid", "shipped", "cancelled"]', '$[' || (CASE WHEN n % 9 = 0 THEN 3 ELSE n % 3 END) || ']'),
    CASE WHEN n % 10 = 0 THEN 'Please gift-wrap it.' END
FROM seq;

CREATE TABLE order_items (
    order_id INTEGER NOT NULL REFERENCES orders (id),
    product_id INTEGER NOT NULL REFERENCES products (id),
    quantity INTEGER NOT NULL DEFAULT 1 CHECK (quantity > 0),
    unit_price NUMERIC(10, 2) NOT NULL,
    PRIMARY KEY (order_id, product_id)
);

INSERT INTO order_items (order_id, product_id, quantity, unit_price)
WITH RECURSIVE seq (n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM seq WHERE n < 2400)
SELECT
    1 + (n - 1) / 2,
    1 + ((n - 1) % 2) * 20 + (n / 2) % 20,
    1 + n % 3,
    (SELECT price FROM products WHERE id = 1 + ((n - 1) % 2) * 20 + (n / 2) % 20)
FROM seq;

CREATE VIEW order_totals AS
    SELECT o.id AS order_id, c.name AS customer, o.ordered_at, o.status,
        count(*) AS items, round(sum(i.quantity * i.unit_price), 2) AS total
    FROM orders o
    JOIN customers c ON c.id = o.customer_id
    JOIN order_items i ON i.order_id = o.id
    GROUP BY o.id;

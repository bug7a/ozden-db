-- Bismillah
--
-- sample-shop-sqlite.sql - Ozden DB
-- The SQLite file to try the app with (tools/test-sqlite.sh makes .test-sqlite/shop.sqlite from it): the shop of
-- sample-shop.sql, the same rows, in the types a SQLite database is written with. Run on a new, empty file.
-- - customers: 1284 rows (pages), NULL e-mails, Turkish letters, a NUMERIC, an INTEGER over 2^53 (a number that
--   JavaScript can not hold), a JSON, a BLOB (binary data), a BOOLEAN, a DATETIME.
-- - products, orders: a CHECK of the allowed words, a DATE, a long TEXT; order_items: a primary key of two columns.
-- - log_lines: no primary key (SQLite tells its rows apart by their rowid).
-- - "odd ""name": a table whose name has a space and a double quote; its column "select" is a word of SQL.
-- - recent_orders: a view.
--
-- Started Date: December 2026
-- Webpage: https://bug7a.github.io/
--
-- Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
-- Licensed under the Apache License, Version 2.0
-- SPDX-License-Identifier: Apache-2.0

CREATE TABLE customers (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    email TEXT NULL,
    city TEXT NOT NULL,
    created_at DATETIME NOT NULL,
    is_active BOOLEAN NOT NULL DEFAULT 1,
    balance NUMERIC(12, 2) NOT NULL DEFAULT 0,
    external_id INTEGER NULL,
    preferences JSON NULL,
    avatar BLOB NULL
);

CREATE INDEX customers_city ON customers (city);

-- WHY json_extract: SQLite has no arrays (ELT of MySQL); the n-th word of a JSON list
INSERT INTO customers (name, email, city, created_at, is_active, balance, external_id, preferences, avatar)
WITH RECURSIVE seq (n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM seq WHERE n < 1284)
SELECT
    json_extract('["Ayşe", "John", "Elif", "Marco", "Zeynep", "Lena", "Mehmet", "Sofia", "Can", "Emma", "Deniz", "Çağla"]', '$[' || (n % 12) || ']')
        || ' ' ||
        json_extract('["Yılmaz", "Smith", "Kaya", "Rossi", "Demir", "Fischer", "Öz", "García", "Arslan", "Şahin"]', '$[' || ((n / 12) % 10) || ']'),
    CASE WHEN n % 9 = 0 THEN NULL ELSE 'user' || n || '@example.com' END,
    json_extract('["İstanbul", "Ankara", "İzmir", "London", "Roma", "Berlin", "Madrid", "Bursa", "Antalya", "Leeds"]', '$[' || (n % 10) || ']'),
    datetime('2026-01-01 08:00:00', '+' || (n * 377) || ' minutes'),
    n % 7 <> 0,
    -- WHY in cents: % of SQLite makes its operands whole numbers; (n * 37.13) % 5000 of MySQL, exactly
    (n * 3713 % 500000) / 100.0,
    CASE WHEN n % 5 = 0 THEN 9007199254740993 + n END,
    CASE WHEN n % 4 = 0 THEN json_object('lang', json_extract('["tr", "en", "de"]', '$[' || (n % 3) || ']'), 'mails', json(CASE WHEN n % 2 = 0 THEN 'true' ELSE 'false' END)) END,
    CASE WHEN n % 6 = 0 THEN unhex('89504E47' || printf('%08X', n)) END
FROM seq;

CREATE TABLE products (
    id INTEGER PRIMARY KEY,
    sku TEXT NOT NULL,
    title TEXT NOT NULL,
    price NUMERIC(10, 2) NOT NULL,
    stock INTEGER NOT NULL DEFAULT 0,
    category TEXT NOT NULL CHECK (category IN ('book', 'music', 'game', 'tool')),
    description TEXT NULL
);

CREATE UNIQUE INDEX products_sku ON products (sku);

INSERT INTO products (sku, title, price, stock, category, description)
WITH RECURSIVE seq (n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM seq WHERE n < 40)
SELECT
    'P-' || printf('%06d', n),
    json_extract('["The book of", "Songs of", "A game of", "A tool for"]', '$[' || (n % 4) || ']') || ' '
        || json_extract('["stars", "rivers", "kings", "robots", "gardens", "ships", "clocks", "maps"]', '$[' || (n % 8) || ']'),
    (499 + n * 730 % 9000) / 100.0,
    (n * 13) % 120,
    json_extract('["book", "music", "game", "tool"]', '$[' || (n % 4) || ']'),
    CASE WHEN n % 3 = 0 THEN NULL ELSE 'A long description of product ' || n || '.' || char(10) || 'It has two lines.' END
FROM seq;

CREATE TABLE orders (
    id INTEGER PRIMARY KEY,
    customer_id INTEGER NOT NULL,
    ordered_on DATE NOT NULL,
    status TEXT NOT NULL DEFAULT 'new' CHECK (status IN ('new', 'paid', 'sent', 'cancelled')),
    note TEXT NULL,
    CONSTRAINT orders_customer FOREIGN KEY (customer_id) REFERENCES customers (id)
);

CREATE INDEX orders_customer_id ON orders (customer_id);

INSERT INTO orders (customer_id, ordered_on, status, note)
WITH RECURSIVE seq (n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM seq WHERE n < 3000)
SELECT
    1 + (n * 7) % 1284,
    date('2026-01-01', '+' || (n % 330) || ' days'),
    json_extract('["new", "paid", "sent", "cancelled"]', '$[' || (n % 4) || ']'),
    CASE WHEN n % 10 = 0 THEN 'Please gift-wrap it.' END
FROM seq;

CREATE TABLE order_items (
    order_id INTEGER NOT NULL,
    product_id INTEGER NOT NULL,
    quantity INTEGER NOT NULL DEFAULT 1 CHECK (quantity > 0),
    unit_price NUMERIC(10, 2) NOT NULL,
    PRIMARY KEY (order_id, product_id),
    CONSTRAINT items_order FOREIGN KEY (order_id) REFERENCES orders (id),
    CONSTRAINT items_product FOREIGN KEY (product_id) REFERENCES products (id)
);

INSERT INTO order_items (order_id, product_id, quantity, unit_price)
WITH RECURSIVE seq (n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM seq WHERE n < 6000)
SELECT
    1 + (n - 1) / 2,
    1 + ((n - 1) % 2) * 20 + (n / 2) % 20,
    1 + n % 3,
    (499 + n * 310 % 9000) / 100.0
FROM seq;

CREATE TABLE log_lines (
    logged_at DATETIME NOT NULL,
    level TEXT NOT NULL,
    message TEXT NOT NULL
);

INSERT INTO log_lines VALUES
    ('2026-12-01 09:00:00', 'info', 'The shop is open.'),
    ('2026-12-01 09:00:00', 'info', 'The shop is open.'),
    ('2026-12-01 09:05:12', 'warning', 'A slow page: 1.2 s');

CREATE TABLE "odd ""name" (
    id INTEGER NOT NULL PRIMARY KEY,
    "select" TEXT NULL,
    "<b>html</b>" TEXT NULL
);

INSERT INTO "odd ""name" VALUES (1, 'a word of SQL', '<img src=x onerror=alert(1)>'), (2, NULL, 'plain');

CREATE VIEW recent_orders AS
    SELECT o.id, c.name, o.ordered_on, o.status
    FROM orders o JOIN customers c ON c.id = o.customer_id
    WHERE o.ordered_on >= '2026-11-01';

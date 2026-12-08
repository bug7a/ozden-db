-- Bismillah
--
-- sample-shop.sql - Ozden DB
-- The sample data of the test server (tools/test-mysql.sh): a small shop, made to try what an editor meets.
-- - customers: 1284 rows (pages), NULL e-mails, Turkish letters, a DECIMAL, a BIGINT UNSIGNED over 2^53 (a number
--   that JavaScript can not hold), a JSON, a VARBINARY (binary data), a TINYINT(1), a DATETIME.
-- - products, orders: ENUM, DATE, TEXT; order_items: a primary key of two columns.
-- - log_lines: no primary key (a row can not be told apart: the editor does not change it).
-- - `odd ``name`: a table whose name has a space and a backtick; its column `select` is a word of SQL.
-- - recent_orders: a view.
-- The database "shop" is made anew each time this file runs. The same file loads into MySQL 8 and MariaDB 10.11+.
--
-- Started Date: December 2026
-- Webpage: https://bug7a.github.io/
--
-- Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
-- Licensed under the Apache License, Version 2.0
-- SPDX-License-Identifier: Apache-2.0

DROP DATABASE IF EXISTS shop;
-- WHY the collation only in a comment of MariaDB: MySQL 8 takes utf8mb4_0900_ai_ci (its default), which MariaDB does
-- not know; uca1400_ai_ci is the same kind (Unicode, no case, no accents)
CREATE DATABASE shop CHARACTER SET utf8mb4 /*M! COLLATE utf8mb4_uca1400_ai_ci */;
USE shop;

-- WHY a table of numbers and not WITH RECURSIVE: MySQL and MariaDB name the limit of a recursion differently
-- (cte_max_recursion_depth, max_recursive_iterations); this one is dropped after the rows are made
CREATE TABLE sample_digits (d INT NOT NULL);
INSERT INTO sample_digits VALUES (0), (1), (2), (3), (4), (5), (6), (7), (8), (9);
CREATE TABLE sample_numbers (n INT NOT NULL PRIMARY KEY);
INSERT INTO sample_numbers
SELECT 1 + a.d + 10 * b.d + 100 * c.d + 1000 * e.d FROM sample_digits a, sample_digits b, sample_digits c, sample_digits e;

CREATE TABLE customers (
    id INT UNSIGNED NOT NULL AUTO_INCREMENT,
    name VARCHAR(80) NOT NULL,
    email VARCHAR(120) NULL,
    city VARCHAR(60) NOT NULL,
    created_at DATETIME NOT NULL,
    is_active TINYINT(1) NOT NULL DEFAULT 1,
    balance DECIMAL(12, 2) NOT NULL DEFAULT 0,
    external_id BIGINT UNSIGNED NULL,
    preferences JSON NULL,
    avatar VARBINARY(64) NULL,
    PRIMARY KEY (id),
    KEY city (city)
);

INSERT INTO customers (name, email, city, created_at, is_active, balance, external_id, preferences, avatar)
SELECT
    CONCAT(
        ELT(1 + n % 12, 'Ayşe', 'John', 'Elif', 'Marco', 'Zeynep', 'Lena', 'Mehmet', 'Sofia', 'Can', 'Emma', 'Deniz', 'Çağla'),
        ' ',
        ELT(1 + (n DIV 12) % 10, 'Yılmaz', 'Smith', 'Kaya', 'Rossi', 'Demir', 'Fischer', 'Öz', 'García', 'Arslan', 'Şahin')
    ),
    IF(n % 9 = 0, NULL, CONCAT('user', n, '@example.com')),
    ELT(1 + n % 10, 'İstanbul', 'Ankara', 'İzmir', 'London', 'Roma', 'Berlin', 'Madrid', 'Bursa', 'Antalya', 'Leeds'),
    TIMESTAMP('2026-01-01 08:00:00') + INTERVAL (n * 377) MINUTE,
    n % 7 <> 0,
    ROUND((n * 37.13) % 5000, 2),
    IF(n % 5 = 0, 9007199254740993 + n, NULL),
    -- WHY a text and not JSON_OBJECT: MariaDB would write the condition as 1 / 0, MySQL as true / false
    IF(n % 4 = 0, CONCAT('{"lang": "', ELT(1 + n % 3, 'tr', 'en', 'de'), '", "mails": ', IF(n % 2 = 0, 'true', 'false'), '}'), NULL),
    IF(n % 6 = 0, UNHEX(CONCAT('89504E47', LPAD(HEX(n), 8, '0'))), NULL)
FROM sample_numbers WHERE n <= 1284 ORDER BY n;

CREATE TABLE products (
    id INT UNSIGNED NOT NULL AUTO_INCREMENT,
    sku CHAR(8) NOT NULL,
    title VARCHAR(120) NOT NULL,
    price DECIMAL(10, 2) NOT NULL,
    stock SMALLINT NOT NULL DEFAULT 0,
    category ENUM('book', 'music', 'game', 'tool') NOT NULL,
    description TEXT NULL,
    PRIMARY KEY (id),
    UNIQUE KEY sku (sku)
);

INSERT INTO products (sku, title, price, stock, category, description)
SELECT
    CONCAT('P-', LPAD(n, 6, '0')),
    CONCAT(ELT(1 + n % 4, 'The book of', 'Songs of', 'A game of', 'A tool for'), ' ', ELT(1 + n % 8, 'stars', 'rivers', 'kings', 'robots', 'gardens', 'ships', 'clocks', 'maps')),
    ROUND(4.99 + (n * 7.3) % 90, 2),
    (n * 13) % 120,
    ELT(1 + n % 4, 'book', 'music', 'game', 'tool'),
    IF(n % 3 = 0, NULL, CONCAT('A long description of product ', n, '.\nIt has two lines.'))
FROM sample_numbers WHERE n <= 40 ORDER BY n;

CREATE TABLE orders (
    id INT UNSIGNED NOT NULL AUTO_INCREMENT,
    customer_id INT UNSIGNED NOT NULL,
    ordered_on DATE NOT NULL,
    status ENUM('new', 'paid', 'sent', 'cancelled') NOT NULL DEFAULT 'new',
    note VARCHAR(200) NULL,
    PRIMARY KEY (id),
    KEY customer_id (customer_id),
    CONSTRAINT orders_customer FOREIGN KEY (customer_id) REFERENCES customers (id)
);

INSERT INTO orders (customer_id, ordered_on, status, note)
SELECT
    1 + (n * 7) % 1284,
    DATE('2026-01-01') + INTERVAL (n % 330) DAY,
    ELT(1 + n % 4, 'new', 'paid', 'sent', 'cancelled'),
    IF(n % 10 = 0, 'Please gift-wrap it.', NULL)
FROM sample_numbers WHERE n <= 3000 ORDER BY n;

CREATE TABLE order_items (
    order_id INT UNSIGNED NOT NULL,
    product_id INT UNSIGNED NOT NULL,
    quantity SMALLINT UNSIGNED NOT NULL DEFAULT 1,
    unit_price DECIMAL(10, 2) NOT NULL,
    PRIMARY KEY (order_id, product_id),
    CONSTRAINT items_order FOREIGN KEY (order_id) REFERENCES orders (id),
    CONSTRAINT items_product FOREIGN KEY (product_id) REFERENCES products (id)
);

INSERT INTO order_items (order_id, product_id, quantity, unit_price)
SELECT
    1 + (n - 1) DIV 2,
    1 + ((n - 1) % 2) * 20 + (n DIV 2) % 20,
    1 + n % 3,
    ROUND(4.99 + (n * 3.1) % 90, 2)
FROM sample_numbers WHERE n <= 6000 ORDER BY n;

DROP TABLE sample_numbers, sample_digits;

CREATE TABLE log_lines (
    logged_at DATETIME NOT NULL,
    level VARCHAR(10) NOT NULL,
    message VARCHAR(255) NOT NULL
);

INSERT INTO log_lines VALUES
    ('2026-12-01 09:00:00', 'info', 'The shop is open.'),
    ('2026-12-01 09:00:00', 'info', 'The shop is open.'),
    ('2026-12-01 09:05:12', 'warning', 'A slow page: 1.2 s');

CREATE TABLE `odd ``name` (
    id INT NOT NULL PRIMARY KEY,
    `select` VARCHAR(40) NULL,
    `<b>html</b>` VARCHAR(40) NULL
);

INSERT INTO `odd ``name` VALUES (1, 'a word of SQL', '<img src=x onerror=alert(1)>'), (2, NULL, 'plain');

CREATE VIEW recent_orders AS
    SELECT o.id, c.name, o.ordered_on, o.status
    FROM orders o JOIN customers c ON c.id = o.customer_id
    WHERE o.ordered_on >= '2026-11-01';
